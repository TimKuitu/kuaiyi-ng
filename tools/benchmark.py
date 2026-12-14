"""Windows 本机基准。使用临时配置和回环模拟接口，不读取日常配置。"""
import ctypes as c
from ctypes import wintypes as w
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import re
import shutil
import statistics
import subprocess
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / "target/x86_64-pc-windows-gnu/release/kuaiyi-ng.exe"


class Memory(c.Structure):
    _fields_ = [("cb", w.DWORD), ("faults", w.DWORD)] + [
        (name, c.c_size_t) for name in
        ("peak_ws", "ws", "peak_pool", "pool", "peak_nonpaged", "nonpaged",
         "pagefile", "peak_pagefile", "private")
    ]


get_memory = c.windll.psapi.GetProcessMemoryInfo
get_memory.argtypes = [w.HANDLE, c.POINTER(Memory), w.DWORD]
get_gui = c.windll.user32.GetGuiResources
get_gui.argtypes = [w.HANDLE, w.DWORD]


class Mock(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if b"quick brown fox" not in body:
            self.send_error(400)
            return
        response = b'{"choices":[{"message":{"content":"GUI_SMOKE_OK"}}]}'
        self.send_response(200)
        self.send_header("Content-Length", str(len(response)))
        self.end_headers()
        self.wfile.write(response)


def sample(exe, port, probe=False):
    data = exe.parent / "fastT"
    data.mkdir(exist_ok=True)
    (data / "config").write_text(
        f"[AI翻译]\n启用=1\n地址=http://127.0.0.1:{port}\n密钥=mock\n模型=test\n",
        encoding="gbk",
    )
    log = data / "run.log"
    log.unlink(missing_ok=True)
    result = data / "test.log"
    result.unlink(missing_ok=True)
    args = [exe, "-testtranslate"]
    if probe:
        args.append("-testlazysettings")
    start = time.perf_counter()
    with subprocess.Popen(args, cwd=exe.parent) as proc:
        while True:
            if proc.poll() is not None or time.perf_counter() - start > 10:
                raise RuntimeError("未等到启动日志")
            try:
                if "托盘与热键注册完成".encode() in log.read_bytes():
                    break
            except (FileNotFoundError, PermissionError):
                pass
            time.sleep(0.002)
        elapsed = (time.perf_counter() - start) * 1000
        mem = Memory()
        mem.cb = c.sizeof(mem)
        # 仅测量本脚本启动的子进程，在定时器发起翻译前采样。
        handle = int(proc._handle)
        if not get_memory(handle, c.byref(mem), mem.cb):
            raise c.WinError()
        gdi = get_gui(handle, 0)
        if proc.wait(timeout=22) or b"TEST-RESULT: OK GUI_SMOKE_OK" not in result.read_bytes():
            raise RuntimeError("主窗口翻译自测失败")
        records = log.read_bytes()
        created = re.findall(rb"elapsed_us=(\d+)", records)
        if probe:
            if len(created) != 1 or b"lazy=true reused=true" not in records:
                raise RuntimeError("设置窗口延迟创建或复用失败")
            return int(created[0]) / 1000
        if created or "设置窗口创建完成".encode() in records:
            raise RuntimeError("启动时意外创建设置窗口")
        return (round(elapsed, 2), round(mem.ws / 2**20, 2),
                round(mem.private / 2**20, 2), gdi)


def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as folder:
        exe = Path(folder) / "benchmark.exe"
        shutil.copyfile(EXE, exe)
        with HTTPServer(("127.0.0.1", 0), Mock) as server:
            worker = threading.Thread(target=server.serve_forever, daemon=True)
            worker.start()
            try:
                print("run,ready_ms,working_set_MiB,private_MiB,gdi")
                rows = []
                for i in range(6):
                    row = sample(exe, server.server_port)
                    print(i or "warmup", *row, sep=",")
                    if i:
                        rows.append(row)
                print("median", *map(statistics.median, zip(*rows)), sep=",")
                costs = [sample(exe, server.server_port, probe=True) for _ in range(3)]
                print("settings_build_ms", *costs, sep=",")
            finally:
                server.shutdown()
                worker.join()


if __name__ == "__main__":
    main()
