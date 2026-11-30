//! 复制自动保存（文本侧）：把复制的文本追加到 `缓存目录\copied.txt`（UTF-8，带时间戳）。
//! 图片侧（PNG 编码依赖 GDI+）在 `ui::snip_ui::auto_save_copied_image`。
//! 开关由设置页控制（复制文本自动保存），本模块不读配置，调用方决定是否调用。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use crate::core::win32::{GetLocalTime, SYSTEMTIME};

/// 追加一条复制文本到 `dir\copied.txt`，条目格式 `[YYYY-MM-DD HH:MM:SS] 文本`。
/// 多行文本原样保留（条目可能占多行）。dir/文本为空或写入失败返回 false，
/// 调用方据此提示「自动保存失败」，不影响剪贴板复制本身。
pub fn append_copied_text(dir: &str, text: &str) -> bool {
    if dir.trim().is_empty() || text.trim().is_empty() {
        return false;
    }
    let _ = std::fs::create_dir_all(dir);
    let path = Path::new(dir).join("copied.txt");
    let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) else {
        return false;
    };
    let mut st = SYSTEMTIME::default();
    // SAFETY: GetLocalTime 写入有效栈上 SYSTEMTIME 结构体
    unsafe { GetLocalTime(&mut st) };
    let entry = format!(
        "[{:04}-{:02}-{:02} {:02}:{:02}:{:02}] {}\n",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, text
    );
    f.write_all(entry.as_bytes()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_creates_and_accumulates() {
        let dir = std::env::temp_dir().join("ky_copylog_test");
        let _ = std::fs::remove_dir_all(&dir);
        let dir_s = dir.to_string_lossy().into_owned();
        assert!(append_copied_text(&dir_s, "dataRcvd"));
        assert!(append_copied_text(&dir_s, "你好\n世界"));
        let content = std::fs::read_to_string(dir.join("copied.txt")).expect("read copied.txt");
        // 第一条 1 行 + 第二条 2 行（多行文本原样保留）
        assert_eq!(content.lines().count(), 3);
        assert!(content.contains("] dataRcvd\n"));
        assert!(content.ends_with("你好\n世界\n"));
        // 时间戳前缀 [YYYY-MM-DD HH:MM:SS] 共 21 字符
        assert!(content.starts_with('['));
        assert_eq!(content.as_bytes()[20], b']');
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_dir_or_text_rejected() {
        assert!(!append_copied_text("", "x"));
        assert!(!append_copied_text("C:\\", "   "));
    }
}