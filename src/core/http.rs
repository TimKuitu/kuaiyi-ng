//! HTTP 客户端：基于系统 WinINet（自动保持 Cookie），供翻译引擎与检查更新使用

use crate::core::log::log_write;
use crate::core::str_util::{decode_utf8_c_bytes, to_c_bytes};
use crate::core::win32::{
    GetLastError, HttpOpenRequestA, HttpQueryInfoA, HttpSendRequestA, InternetCloseHandle,
    InternetConnectA, InternetCrackUrlA, InternetOpenA, InternetOpenUrlA, InternetReadFile,
    InternetSetOptionA, DWORD, HINTERNET, HTTP_QUERY_CONTENT_LENGTH, HTTP_QUERY_FLAG_NUMBER,
    HTTP_QUERY_LOCATION, HTTP_QUERY_STATUS_CODE, INTERNET_FLAG_KEEP_CONNECTION,
    INTERNET_FLAG_NO_AUTO_REDIRECT, INTERNET_FLAG_NO_CACHE_WRITE, INTERNET_FLAG_RELOAD,
    INTERNET_FLAG_SECURE, INTERNET_OPEN_TYPE_PRECONFIG, INTERNET_OPTION_CONNECT_TIMEOUT,
    INTERNET_OPTION_RECEIVE_TIMEOUT, INTERNET_OPTION_SEND_TIMEOUT, INTERNET_SCHEME_HTTPS,
    INTERNET_SERVICE_HTTP, URL_COMPONENTSA,
};
use std::io::Write;
use std::io::{self, Read};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{LazyLock, Mutex};

/// 单次 HTTP 响应最大读取上限（6MB）
pub const FY_HTTP_MAX: usize = 6 * 1024 * 1024;

const USER_AGENT: &[u8] = b"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36\0";

#[derive(Clone, Copy)]
struct SessionHandle(HINTERNET);

// SAFETY: WinINet HINTERNET 会话句柄支持跨线程并发创建请求句柄，且仅在进程级单次初始化后只读复用
unsafe impl Send for SessionHandle {}

static HTTP_SESSION: LazyLock<Mutex<Option<SessionHandle>>> = LazyLock::new(|| Mutex::new(None));

fn get_session() -> Option<HINTERNET> {
    let mut guard = HTTP_SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = *guard {
        return Some(s.0);
    }
    // SAFETY: USER_AGENT 以 '\0' 结尾，参数符合 InternetOpenA 规范
    let h = unsafe {
        InternetOpenA(
            USER_AGENT.as_ptr(),
            INTERNET_OPEN_TYPE_PRECONFIG,
            null(),
            null(),
            0,
        )
    };
    if h.is_null() {
        return None;
    }
    for (option, ms) in TIMEOUTS {
        // SAFETY: 会话尚未发布，设置值为有效 DWORD。
        if unsafe {
            InternetSetOptionA(
                h,
                option,
                (&raw const ms).cast(),
                size_of::<DWORD>() as DWORD,
            )
        } == 0
        {
            log_write(
                "HTTP",
                &format!("设置超时失败 option={option} err={}", last_err()),
            );
            drop(InternetHandle(h));
            return None;
        }
    }
    *guard = Some(SessionHandle(h));
    Some(h)
}

const TIMEOUTS: [(DWORD, DWORD); 3] = [
    (INTERNET_OPTION_CONNECT_TIMEOUT, 8000),
    (INTERNET_OPTION_RECEIVE_TIMEOUT, 15000),
    (INTERNET_OPTION_SEND_TIMEOUT, 15000),
];

/// 每个连接、请求只交给一个所有者，按请求、连接的逆序释放。
struct InternetHandle(HINTERNET);
impl Drop for InternetHandle {
    fn drop(&mut self) {
        // SAFETY: 仅包装成功创建的非空句柄，不包装共享会话。
        unsafe {
            InternetCloseHandle(self.0);
        }
    }
}

impl Read for InternetHandle {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut got = 0;
        // SAFETY: 最大读取量不超过切片容量或 DWORD 范围。
        let ok = unsafe {
            InternetReadFile(
                self.0,
                out.as_mut_ptr().cast(),
                out.len().min(u32::MAX as usize) as DWORD,
                &mut got,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(got as usize)
    }
}

fn bounded_body(reader: impl Read, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(limit.min(64 * 1024));
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "响应超过大小上限",
        ));
    }
    Ok(bytes)
}

fn read_all_handle(handle: &mut InternetHandle) -> Option<Vec<u8>> {
    bounded_body(handle, FY_HTTP_MAX)
        .map_err(|e| log_write("HTTP", &format!("响应读取失败：{e}")))
        .ok()
}

fn last_err() -> DWORD {
    // SAFETY: Win32 GetLastError 无前提条件
    unsafe { GetLastError() }
}

/// 发起 HTTP(S) GET 请求并返回 UTF-8 响应文本
pub fn http_get(url: &str, extra_headers: Option<&str>) -> Option<String> {
    let session = get_session()?;
    let headers = match extra_headers {
        Some(eh) => format!(
            "Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8\r\n{eh}"
        ),
        None => "Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8\r\n"
            .to_string(),
    };
    let c_url = to_c_bytes(url);
    let c_hdr = to_c_bytes(&headers);
    let flags = INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE | INTERNET_FLAG_KEEP_CONNECTION;

    // SAFETY: session 有效，c_url 和 c_hdr 以 '\0' 结尾，dwHeadersLength = u32::MAX 表示由 API 按 NUL 计长
    let h_file =
        unsafe { InternetOpenUrlA(session, c_url.as_ptr(), c_hdr.as_ptr(), u32::MAX, flags, 0) };
    if h_file.is_null() {
        log_write("HTTP", &format!("GET 失败 err={}", last_err()));
        return None;
    }
    let bytes = read_all_handle(&mut InternetHandle(h_file))?;
    log_write("HTTP", &format!("GET 返回 {}字节", bytes.len()));
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

struct ParsedUrl {
    host: String,
    path: String,
    port: u16,
    secure: bool,
}

fn crack_url(url: &str) -> Option<ParsedUrl> {
    let c_url = to_c_bytes(url);
    let mut host_buf = [0u8; 256];
    let mut path_buf = [0u8; 2048];
    let mut uc = URL_COMPONENTSA {
        dwStructSize: size_of::<URL_COMPONENTSA>() as DWORD,
        lpszScheme: null_mut(),
        dwSchemeLength: 0,
        nScheme: 0,
        lpszHostName: host_buf.as_mut_ptr(),
        dwHostNameLength: host_buf.len() as DWORD,
        nPort: 0,
        lpszUserName: null_mut(),
        dwUserNameLength: 0,
        lpszPassword: null_mut(),
        dwPasswordLength: 0,
        lpszUrlPath: path_buf.as_mut_ptr(),
        dwUrlPathLength: path_buf.len() as DWORD,
        lpszExtraInfo: null_mut(),
        dwExtraInfoLength: 0,
    };
    // SAFETY: uc 已设置正确 dwStructSize 与有效接收缓冲区，c_url 以 '\0' 结尾
    let ok = unsafe { InternetCrackUrlA(c_url.as_ptr(), 0, 0, &mut uc) };
    if ok == 0 {
        return None;
    }
    let secure = uc.nScheme == INTERNET_SCHEME_HTTPS;
    let port = if uc.nPort != 0 {
        uc.nPort
    } else if secure {
        443
    } else {
        80
    };
    let host = decode_utf8_c_bytes(&host_buf);
    let mut path = decode_utf8_c_bytes(&path_buf);
    if path.is_empty() {
        path.push('/');
    }
    Some(ParsedUrl {
        host,
        path,
        port,
        secure,
    })
}

fn http_post_raw<F>(url: &str, body_bytes: &[u8], tag: &str, build_headers: F) -> Option<String>
where
    F: FnOnce(&str) -> String,
{
    let session = get_session()?;
    let Some(parsed) = crack_url(url) else {
        log_write(tag, &format!("{tag} 地址解析失败 err={}", last_err()));
        return None;
    };

    let c_host = to_c_bytes(&parsed.host);
    // SAFETY: session 有效，c_host 以 '\0' 结尾
    let h_conn = unsafe {
        InternetConnectA(
            session,
            c_host.as_ptr(),
            parsed.port,
            null(),
            null(),
            INTERNET_SERVICE_HTTP,
            0,
            0,
        )
    };
    if h_conn.is_null() {
        log_write(
            tag,
            &format!("{tag} 连接 {} 失败 err={}", parsed.host, last_err()),
        );
        return None;
    }

    let _connection = InternetHandle(h_conn);
    let c_verb = b"POST\0";
    let c_path = to_c_bytes(&parsed.path);
    let c_ver = b"HTTP/1.1\0";
    let mut flags = INTERNET_FLAG_KEEP_CONNECTION | INTERNET_FLAG_NO_CACHE_WRITE;
    if parsed.secure {
        flags |= INTERNET_FLAG_SECURE;
    }

    // SAFETY: h_conn 有效，字符串参数均以 '\0' 结尾
    let h_req = unsafe {
        HttpOpenRequestA(
            h_conn,
            c_verb.as_ptr(),
            c_path.as_ptr(),
            c_ver.as_ptr(),
            null(),
            null(),
            flags,
            0,
        )
    };
    if h_req.is_null() {
        log_write(tag, &format!("{tag} 打开请求失败 err={}", last_err()));
        return None;
    }
    let mut request = InternetHandle(h_req);

    let hdr_str = build_headers(&parsed.host);
    let c_hdr = to_c_bytes(&hdr_str);
    let opt_ptr = if body_bytes.is_empty() {
        null()
    } else {
        body_bytes.as_ptr().cast()
    };

    // SAFETY: h_req 有效，c_hdr 以 '\0' 结尾，opt_ptr 指向 body_bytes.len() 字节可读内存
    let sent = unsafe {
        HttpSendRequestA(
            h_req,
            c_hdr.as_ptr(),
            u32::MAX,
            opt_ptr,
            body_bytes.len() as DWORD,
        )
    };
    if sent == 0 {
        log_write(tag, &format!("{tag} 发送失败 err={}", last_err()));
        return None;
    }
    let bytes = read_all_handle(&mut request)?;
    log_write(tag, &format!("{tag} 返回 {}字节", bytes.len()));
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// 发送 `application/x-www-form-urlencoded` POST 请求
pub fn http_post(url: &str, referer: Option<&str>, form: &str) -> Option<String> {
    log_write("HTTP", &format!("POST {url} form={}字节", form.len()));
    let ref_str = referer.unwrap_or(url);
    http_post_raw(url, form.as_bytes(), "POST", |host| {
        format!(
            "Content-Type: application/x-www-form-urlencoded\r\n\
             Accept: */*\r\n\
             Origin: https://{host}\r\n\
             Referer: {ref_str}\r\n"
        )
    })
}

/// 发送 `application/json` POST 请求（携带 Bearer 认证头）
pub fn http_post_json(url: &str, bearer: &str, json: &str) -> Option<String> {
    http_post_raw(url, json.as_bytes(), "POST_JSON", |_| {
        format!(
            "Content-Type: application/json\r\n\
             Accept: application/json\r\n\
             Authorization: Bearer {bearer}\r\n"
        )
    })
}

fn query_number(handle: &InternetHandle, field: DWORD) -> Option<DWORD> {
    let mut value: DWORD = 0;
    let mut size = size_of::<DWORD>() as DWORD;
    // SAFETY: 仅查询 HTTP 数值字段。
    let ok = unsafe {
        HttpQueryInfoA(
            handle.0,
            field | HTTP_QUERY_FLAG_NUMBER,
            (&raw mut value).cast(),
            &mut size,
            null_mut(),
        )
    };
    (ok != 0).then_some(value)
}

fn copy_download(
    mut input: impl Read,
    dest: &Path,
    total: Option<DWORD>,
    min_size: i64,
    progress: Option<fn(i64, i64)>,
) -> io::Result<i64> {
    super::atomic_file::replace(dest, |file| {
        let mut buf = vec![0; 65536];
        let mut done = 0i64;
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            done += n as i64;
            if let Some(cb) = progress {
                cb(done, total.map(i64::from).unwrap_or(-1));
            }
        }
        if total.is_some_and(|len| done != i64::from(len)) {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "下载长度与响应头不一致",
            ));
        }
        if done < min_size {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "下载文件过小"));
        }
        Ok(done)
    })
}

pub(super) fn download_checked(
    url: &str,
    dest: &Path,
    min_size: i64,
    progress: Option<fn(i64, i64)>,
) -> io::Result<i64> {
    let session = get_session().ok_or_else(|| io::Error::other("无法初始化网络会话"))?;
    let c_url = to_c_bytes(url);
    let flags = INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE | INTERNET_FLAG_KEEP_CONNECTION;
    // SAFETY: c_url 以 NUL 结尾，session 在进程期间有效。
    let raw = unsafe { InternetOpenUrlA(session, c_url.as_ptr(), null(), 0, flags, 0) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let handle = InternetHandle(raw);
    let status =
        query_number(&handle, HTTP_QUERY_STATUS_CODE).ok_or_else(io::Error::last_os_error)?;
    if status != 200 {
        return Err(io::Error::other(format!("HTTP {status}")));
    }
    let total = query_number(&handle, HTTP_QUERY_CONTENT_LENGTH);
    copy_download(handle, dest, total, min_size, progress)
}

/// 兼容原下载入口，失败返回 -1。
pub fn http_download<P: AsRef<Path>>(url: &str, dest: P, progress: Option<fn(i64, i64)>) -> i64 {
    download_checked(url, dest.as_ref(), 1, progress).unwrap_or_else(|e| {
        log_write("HTTP", &format!("下载失败：{e}"));
        -1
    })
}

/// 发起 GET 请求（禁用自动重定向），返回 `Location` 响应头；无重定向返回 `None`
pub fn http_get_location(url: &str) -> Option<String> {
    let session = get_session()?;
    let c_url = to_c_bytes(url);
    let flags = INTERNET_FLAG_RELOAD
        | INTERNET_FLAG_NO_CACHE_WRITE
        | INTERNET_FLAG_KEEP_CONNECTION
        | INTERNET_FLAG_NO_AUTO_REDIRECT;
    // SAFETY: session 有效，c_url 以 '\0' 结尾
    let h_file = unsafe { InternetOpenUrlA(session, c_url.as_ptr(), null(), 0, flags, 0) };
    if h_file.is_null() {
        return None;
    }
    let _request = InternetHandle(h_file);
    let mut loc = [0u8; 1024];
    let mut cb: DWORD = (loc.len() - 1) as DWORD;
    // SAFETY: 查询 HTTP_QUERY_LOCATION 写入 loc 缓冲区
    let ok = unsafe {
        HttpQueryInfoA(
            h_file,
            HTTP_QUERY_LOCATION,
            loc.as_mut_ptr().cast(),
            &mut cb,
            null_mut(),
        )
    };
    if ok == 0 || cb == 0 {
        return None;
    }
    let n = (cb as usize).min(loc.len());
    let s = decode_utf8_c_bytes(&loc[..n]);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_limit_ok_but_oversize_or_interrupted_fails() {
        assert_eq!(bounded_body(&b"abc"[..], 3).unwrap(), b"abc");
        assert!(bounded_body(&b"abcd"[..], 3).is_err());
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::ConnectionReset.into())
            }
        }
        assert!(bounded_body((&b"ab"[..]).chain(Broken), 4).is_err());
    }
    #[test]
    fn invalid_download_never_replaces_existing_file() {
        let path =
            std::env::temp_dir().join(format!("kuaiyi-download-{}.test", std::process::id()));
        std::fs::write(&path, b"previous").unwrap();
        assert!(copy_download(&b"short"[..], &path, Some(8), 1, None).is_err());
        assert!(copy_download(&b"short"[..], &path, None, 100000, None).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"previous");
        assert_eq!(
            copy_download(&b"complete"[..], &path, Some(8), 1, None).unwrap(),
            8
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"complete");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn wininet_download_checks_status_before_commit() {
        use std::{fs, net::TcpListener, thread};
        let path = std::env::temp_dir().join(format!("kuaiyi-wininet-{}.test", std::process::id()));
        fs::write(&path, b"previous").unwrap();
        for (status, success) in [
            ("404 Not Found", false),
            ("206 Partial Content", false),
            ("200 OK", true),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/test.bin", listener.local_addr().unwrap());
            let server = thread::spawn(move || {
                let (mut client, _) = listener.accept().unwrap();
                let mut header = Vec::new();
                let mut buf = [0; 512];
                while !header.windows(4).any(|s| s == b"\r\n\r\n") {
                    let n = client.read(&mut buf).unwrap();
                    assert!(n > 0);
                    header.extend_from_slice(&buf[..n]);
                }
                write!(
                    client,
                    "HTTP/1.1 {status}\r\nContent-Length: 8\r\nConnection: close\r\n\r\ncomplete"
                )
                .unwrap();
            });
            let result = download_checked(&url, &path, 1, None);
            assert_eq!(result.is_ok(), success, "{status}: {result:?}");
            server.join().unwrap();
            assert_eq!(
                fs::read(&path).unwrap(),
                if success { b"complete" } else { b"previous" }
            );
        }
        fs::remove_file(&path).unwrap();
    }
}
