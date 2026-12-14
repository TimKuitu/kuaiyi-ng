//! 快译NG 核心逻辑层（纯 Rust 重构版）
//!
//! 覆盖原 `core/*.c` 全部能力：
//! - Wave 1：`md5`, `str_util`, `json`, `fmt`
//! - Wave 2：`cfg`, `hist`, `log`
//! - Wave 3：`http`, `baidu`, `ai`, `bing`, `update`
//! - Wave 4：`ocr`

pub mod ai;
mod atomic_file;
pub mod baidu;
pub mod bing;
pub mod cfg;
pub mod copylog;
pub mod fmt;
pub mod hist;
pub mod http;
pub mod json;
pub mod log;
pub mod md5;
pub mod ocr;
pub mod str_util;
pub mod update;
pub mod win32;

pub mod translation;

#[cfg(test)]
use std::sync::Mutex;

/// 翻译方向：按内容自动判断
pub const FY_AUTO: i32 = 0;
/// 翻译方向：中译英
pub const FY_ZH2EN: i32 = 1;
/// 翻译方向：英译中
pub const FY_EN2ZH: i32 = 2;

/// 单词命名格式（旧版兼容）
pub const FY_FMT_RAW: i32 = 0;
pub const FY_FMT_LOWER: i32 = 1;
pub const FY_FMT_UPPER: i32 = 2;
pub const FY_FMT_CAMEL: i32 = 3;
pub const FY_FMT_SNAKE: i32 = 4;
pub const FY_FMT_KEBAB: i32 = 5;

/// 回退链标志：跳过单词词典查询，仅做文本翻译
pub const FY_CHAIN_NO_DICT: i32 = 1;
/// 回退链标志：优先百度 → 必应 → AI（适合低延迟截屏 OCR）
pub const FY_CHAIN_PREFER_BAIDU: i32 = 2;

// 同步 WinINet 适配器使用线程内诊断，路由在当前调用结束前取出错误。
thread_local! {
    static LAST_ERROR: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

pub fn set_error(msg: &str) {
    LAST_ERROR.with_borrow_mut(|s| msg.clone_into(s));
    log::log_write("错误", msg);
}

pub fn last_error() -> String {
    LAST_ERROR.with_borrow(Clone::clone)
}

fn clear_error() {
    LAST_ERROR.with_borrow_mut(String::clear);
}

#[cfg(test)]
pub(crate) static TEST_GLOBAL_LOCK: Mutex<()> = Mutex::new(());
