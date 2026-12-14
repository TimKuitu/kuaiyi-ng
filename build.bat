@echo off
setlocal
cd /d "%~dp0"
cargo build --release --locked
if errorlevel 1 exit /b 1
if not defined CARGO_TARGET_DIR set "CARGO_TARGET_DIR=target"
echo [BUILD_DONE] %CARGO_TARGET_DIR%\x86_64-pc-windows-gnu\release\kuaiyi-ng.exe
exit /b 0
