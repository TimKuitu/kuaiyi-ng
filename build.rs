use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=res/kuaiyi.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-env-changed=CC");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app.res");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    // MinGW tools may misread non-ASCII absolute paths on Windows.
    let output = output.strip_prefix(&root).unwrap_or(&output);
    let out = output.parent().unwrap();
    let cc = env::var_os("CC").unwrap_or_else(|| "gcc".into());
    for lib in [
        "crt2.o",
        "crtbegin.o",
        "crtend.o",
        "libkernel32.a",
        "libgcc.a",
    ] {
        let result = Command::new(&cc)
            .arg(format!("-print-file-name={lib}"))
            .output()
            .expect("Install MinGW gcc or set CC");
        let path = PathBuf::from(String::from_utf8(result.stdout).unwrap().trim());
        assert!(result.status.success() && path.is_file(), "Missing {lib}");
        // crt2 must precede libmingw32 to resolve atexit to the EXE implementation.
        if lib == "crt2.o" {
            let status = Command::new("ar")
                .arg("crs")
                .arg(out.join("libkuaiyi_startup.a"))
                .arg(&path)
                .status()
                .expect("Install MinGW ar");
            assert!(status.success(), "ar failed: {status}");
            println!("cargo:rustc-link-search=native={}", out.display());
            println!("cargo:rustc-link-lib=static:+whole-archive=kuaiyi_startup");
            continue;
        }
        if lib.ends_with(".o") {
            println!("cargo:rustc-link-arg={}", path.display());
            continue;
        }
        println!(
            "cargo:rustc-link-search=native={}",
            path.parent().unwrap().display()
        );
    }
    let tool = env::var_os("WINDRES").unwrap_or_else(|| "windres".into());
    let status = Command::new(tool)
        .args(["app.rc", "-O", "coff", "-o"])
        .arg(output)
        .status()
        .expect("Install MinGW windres or set WINDRES to its executable");
    assert!(status.success(), "windres failed: {status}");
    println!("cargo:rustc-link-arg-bin=kuaiyi-ng={}", output.display());
}
