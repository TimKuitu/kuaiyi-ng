use crate::core::{atomic_file, log::log_write};
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::SystemTime,
};

// ---- 本地短语翻译记忆库（Safe Rust O(1) 索引 LRU + 人工校对锁定） ----

const OCR_CACHE_MAX: usize = 8000;
const OCR_CACHE_HEADER: &str =
    "# 快译NG 截屏翻译本地记忆库（UTF-8，Tab 分隔：原文<Tab>译文；开头加 *<Tab> 表示人工校对永久保留）\r\n";

struct CacheNode {
    key: String,
    raw_en: String,
    zh: String,
    locked: bool,
    prev: Option<usize>,
    next: Option<usize>,
}

struct OcrCache {
    inited: bool,
    dir: PathBuf,
    file_path: PathBuf,
    mtime: Option<SystemTime>,
    needs_newline: bool,
    auto_count: usize,
    nodes: Vec<Option<CacheNode>>,
    free_slots: Vec<usize>,
    map: HashMap<String, usize>,
    head: Option<usize>,
    tail: Option<usize>,
}

static OCR_CACHE: LazyLock<Mutex<OcrCache>> = LazyLock::new(|| {
    Mutex::new(OcrCache {
        inited: false,
        dir: PathBuf::new(),
        file_path: PathBuf::new(),
        mtime: None,
        needs_newline: false,
        auto_count: 0,
        nodes: Vec::new(),
        free_slots: Vec::new(),
        map: HashMap::new(),
        head: None,
        tail: None,
    })
});

fn normalize_cache_key(src: &str) -> String {
    let mut out = String::with_capacity(src.len().min(128));
    let mut prev_sp = true;
    for ch in src.chars() {
        if matches!(ch, ' ' | '\t' | '\r' | '\n') {
            if !prev_sp && out.len() < 127 {
                out.push(' ');
                prev_sp = true;
            }
        } else {
            let lower = if ch.is_ascii_uppercase() {
                ch.to_ascii_lowercase()
            } else {
                ch
            };
            if out.len() + lower.len_utf8() >= 128 {
                break;
            }
            out.push(lower);
            prev_sp = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn can_cache_pair(en: &str, zh: &str) -> bool {
    if en.is_empty() || en.len() > 48 || zh.is_empty() || zh.len() > 120 || en == zh {
        return false;
    }
    let has_alpha = en.bytes().any(|b| b.is_ascii_alphabetic());
    if !has_alpha {
        return false;
    }
    !en.bytes().any(|b| matches!(b, b'\r' | b'\n' | b'\t'))
        && !zh.bytes().any(|b| matches!(b, b'\r' | b'\n' | b'\t'))
}

impl OcrCache {
    fn clear(&mut self) {
        self.nodes.clear();
        self.free_slots.clear();
        self.map.clear();
        self.head = None;
        self.tail = None;
        self.auto_count = 0;
        self.needs_newline = false;
        self.mtime = None;
    }

    fn unlink(&mut self, idx: usize) {
        let (prev, next) = match &self.nodes[idx] {
            Some(n) => (n.prev, n.next),
            None => return,
        };
        if let Some(p) = prev {
            if let Some(pn) = &mut self.nodes[p] {
                pn.next = next;
            }
        } else {
            self.head = next;
        }
        if let Some(nx) = next {
            if let Some(nn) = &mut self.nodes[nx] {
                nn.prev = prev;
            }
        } else {
            self.tail = prev;
        }
        if let Some(cur) = &mut self.nodes[idx] {
            cur.prev = None;
            cur.next = None;
        }
    }

    fn push_front(&mut self, idx: usize) {
        let old_head = self.head;
        if let Some(cur) = &mut self.nodes[idx] {
            cur.prev = None;
            cur.next = old_head;
        }
        if let Some(oh) = old_head {
            if let Some(ohn) = &mut self.nodes[oh] {
                ohn.prev = Some(idx);
            }
        }
        self.head = Some(idx);
        if self.tail.is_none() {
            self.tail = Some(idx);
        }
    }

    fn insert_mem(&mut self, raw_en: &str, zh: &str, locked: bool) {
        let key = normalize_cache_key(raw_en);
        if key.is_empty() {
            return;
        }
        if let Some(&idx) = self.map.get(&key) {
            if let Some(ex) = &mut self.nodes[idx] {
                if ex.locked && !locked {
                    return;
                }
                ex.zh = zh.to_string();
                if locked && !ex.locked {
                    ex.locked = true;
                    if self.auto_count > 0 {
                        self.auto_count -= 1;
                    }
                }
            }
            self.unlink(idx);
            self.push_front(idx);
            return;
        }

        let node = CacheNode {
            key: key.clone(),
            raw_en: raw_en.to_string(),
            zh: zh.to_string(),
            locked,
            prev: None,
            next: None,
        };
        let idx = if let Some(slot) = self.free_slots.pop() {
            self.nodes[slot] = Some(node);
            slot
        } else {
            self.nodes.push(Some(node));
            self.nodes.len() - 1
        };
        self.map.insert(key, idx);
        self.push_front(idx);
        if !locked {
            self.auto_count += 1;
        }
    }

    fn rewrite_file(&self) -> io::Result<()> {
        let mut out = String::from(OCR_CACHE_HEADER);
        // 读取时依次推到表头，磁盘必须从最旧写到最新。
        let mut cur = self.tail;
        while let Some(idx) = cur {
            let node = self.nodes[idx]
                .as_ref()
                .ok_or_else(|| io::Error::other("缓存索引异常"))?;
            if node.locked {
                out.push_str("*\t");
            }
            push_line(&mut out, &node.raw_en, &node.zh);
            cur = node.prev;
        }
        atomic_file::replace(&self.file_path, |file| file.write_all(out.as_bytes()))
    }

    fn load_dir(&mut self, cache_dir: &Path) {
        if cache_dir.as_os_str().is_empty() {
            return;
        }
        let dir_changed = !self.inited || self.dir != cache_dir;
        if dir_changed {
            self.clear();
            self.dir = cache_dir.to_path_buf();
            self.file_path = cache_dir.join("ocr_cache.txt");
            self.inited = true;
            self.mtime = None;
        }

        let meta = match fs::metadata(&self.file_path) {
            Ok(meta) => meta,
            Err(err) => {
                // 手动删除即清空。无法读取时禁止在未知文件上追加或重写。
                self.clear();
                self.inited = err.kind() == io::ErrorKind::NotFound;
                return;
            }
        };
        let cur_mtime = meta.modified().ok();
        if !dir_changed && self.mtime.is_some() && cur_mtime == self.mtime {
            return;
        }

        self.clear();
        if let Ok(content) = fs::read_to_string(&self.file_path) {
            self.needs_newline = !content.is_empty() && !content.ends_with('\n');
            for raw_line in content.lines() {
                let mut line = raw_line.trim_end_matches('\r');
                if let Some(stripped) = line.strip_prefix('\u{FEFF}') {
                    line = stripped;
                }
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let (locked, rest) = if let Some(after) = line.strip_prefix("*\t") {
                    (true, after)
                } else {
                    (false, line)
                };
                let Some((en, zh)) = rest.split_once('\t') else {
                    continue;
                };
                if en.is_empty() || zh.is_empty() {
                    continue;
                }
                self.insert_mem(en, zh, locked);
            }
        } else {
            self.inited = false;
            log_write("OCR", "记忆库读取失败，保留原文件");
            return;
        }
        self.trim_oldest();
        self.mtime = cur_mtime;
    }

    fn lookup(&mut self, en: &str) -> Option<String> {
        if !self.inited || en.is_empty() {
            return None;
        }
        let key = normalize_cache_key(en);
        if key.is_empty() || key.len() > 48 {
            return None;
        }
        let &idx = self.map.get(&key)?;
        let zh = self
            .nodes
            .get(idx)
            .and_then(|n| n.as_ref())
            .map(|n| n.zh.clone())
            .filter(|z| !z.is_empty())?;
        self.unlink(idx);
        self.push_front(idx);
        Some(zh)
    }

    fn trim_oldest(&mut self) {
        let mut cur = self.tail;
        while self.auto_count > OCR_CACHE_MAX {
            let Some(idx) = cur else { break };
            let Some(node) = &self.nodes[idx] else { break };
            cur = node.prev;
            if node.locked {
                continue;
            }
            self.map.remove(&node.key);
            self.unlink(idx);
            self.nodes[idx] = None;
            self.free_slots.push(idx);
            self.auto_count -= 1;
        }
    }

    // 同一张图只提交一次。更新或淘汰时原子替换，纯新增时合并追加。
    fn put_many<'a>(&mut self, pairs: impl Iterator<Item = (&'a str, &'a str)>) -> io::Result<()> {
        if !self.inited {
            return Ok(());
        }
        let mut added = String::new();
        let mut rewrite = false;
        for (en, zh) in pairs {
            if !can_cache_pair(en, zh) {
                continue;
            }
            let key = normalize_cache_key(en);
            if let Some(node) = self.map.get(&key).and_then(|&i| self.nodes[i].as_ref()) {
                if node.locked || node.zh == zh {
                    continue;
                }
                rewrite = true;
            } else if !rewrite {
                if added.is_empty() && self.needs_newline {
                    added.push_str("\r\n");
                }
                push_line(&mut added, en, zh);
            }
            self.insert_mem(en, zh, false);
        }
        if !rewrite && added.is_empty() {
            return Ok(());
        }
        fs::create_dir_all(&self.dir)?;
        if rewrite || self.auto_count > OCR_CACHE_MAX || self.mtime.is_none() {
            self.trim_oldest();
            self.rewrite_file()?;
        } else {
            let mut file = OpenOptions::new().append(true).open(&self.file_path)?;
            file.write_all(added.as_bytes())?;
        }
        self.needs_newline = false;
        self.mtime = fs::metadata(&self.file_path)?.modified().ok();
        Ok(())
    }
}

fn push_line(out: &mut String, en: &str, zh: &str) {
    out.push_str(en);
    out.push('\t');
    out.push_str(zh);
    out.push_str("\r\n");
}

/// 每次操作确认目录归属。网络请求期间不持有缓存锁。
pub(super) struct CacheSession<'a>(&'a Path);
impl<'a> CacheSession<'a> {
    pub(super) fn open(dir: &'a str) -> Self {
        let path = Path::new(dir);
        if !dir.is_empty() {
            OCR_CACHE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .load_dir(path);
        }
        Self(path)
    }

    fn with_cache<T>(&self, op: impl FnOnce(&mut OcrCache) -> T) -> Option<T> {
        if self.0.as_os_str().is_empty() {
            return None;
        }
        let mut cache = OCR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if cache.dir != self.0 {
            cache.load_dir(self.0);
        }
        Some(op(&mut cache))
    }

    pub(super) fn lookup(&self, en: &str) -> Option<String> {
        self.with_cache(|c| c.lookup(en)).flatten()
    }

    pub(super) fn put_many<'b>(&self, pairs: impl Iterator<Item = (&'b str, &'b str)>) {
        self.with_cache(|cache| {
            // 翻译期间用户可能改过校对词条。
            cache.load_dir(self.0);
            if cache.put_many(pairs).is_err() {
                cache.inited = false;
                log_write("OCR", "记忆库写入失败，下次重新读取");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    static LOCK: Mutex<()> = Mutex::new(());
    #[test]
    fn full_batch_preserves_locked_and_recent_items_across_restarts() {
        let _guard = LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("ky-cache-batch-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ocr_cache.txt");
        let mut content = String::from("*\tFile\t校对\r\n");
        for i in 0..OCR_CACHE_MAX {
            push_line(&mut content, &format!("item {i}"), "旧");
        }
        fs::write(&file, content).unwrap();
        let mut cache = OCR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        cache.load_dir(&dir);
        assert!(cache.lookup("item 0").is_some());
        cache
            .put_many([("File", "覆盖"), ("New", "新"), ("Next", "下一个")].into_iter())
            .unwrap();
        cache.inited = false;
        cache.load_dir(&dir);
        cache.put_many([("Last", "末尾")].into_iter()).unwrap();
        assert_eq!(cache.auto_count, OCR_CACHE_MAX);
        assert_eq!(cache.lookup("File").as_deref(), Some("校对"));
        assert!(cache.lookup("item 0").is_some());
        for key in ["item 1", "item 2", "item 3"] {
            assert!(cache.lookup(key).is_none());
        }
        for key in ["Next", "New", "Last"] {
            assert!(cache.lookup(key).is_some());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn respects_external_edits_deletion_and_unreadable_content() {
        let _guard = LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("ky-cache-edit-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ocr_cache.txt");
        let cache = CacheSession::open(dir.to_str().unwrap());
        fs::write(&file, "*\tFile\t校对").unwrap();
        cache.put_many([("File", "自动"), ("New", "新")].into_iter());
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "*\tFile\t校对\r\nNew\t新\r\n"
        );
        fs::remove_file(&file).unwrap();
        let cache = CacheSession::open(dir.to_str().unwrap());
        assert!(cache.lookup("File").is_none());
        fs::write(&file, [0xffu8, 0xfe]).unwrap();
        cache.put_many([("New", "新")].into_iter());
        assert_eq!(fs::read(&file).unwrap(), [0xffu8, 0xfe]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn separate_cache_sessions_do_not_mix_directories() {
        let _guard = LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!(
            "kuaiyi-cache-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let left = base.join("left");
        let right = base.join("right");
        fs::create_dir_all(&left).unwrap();
        fs::create_dir_all(&right).unwrap();
        let a = CacheSession::open(left.to_str().unwrap());
        a.put_many([("File", "文件")].into_iter());
        let b = CacheSession::open(right.to_str().unwrap());
        assert_eq!(b.lookup("File"), None);
        b.put_many([("File", "档案")].into_iter());
        assert_eq!(a.lookup("File").as_deref(), Some("文件"));
        let disabled = CacheSession::open("");
        assert_eq!(disabled.lookup("File"), None);
        disabled.put_many([("File", "禁用")].into_iter());
        assert_eq!(a.lookup("File").as_deref(), Some("文件"));
        assert_eq!(b.lookup("File").as_deref(), Some("档案"));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn test_ocr_cache_lru_and_locked_persistence() {
        let _guard = LOCK.lock().unwrap();
        let dir =
            std::env::temp_dir().join(format!("ky_rust_ocr_cache_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create cache dir");

        let cache_file = dir.join("ocr_cache.txt");
        let init = format!("{OCR_CACHE_HEADER}*\tFile\t文件(校对)\r\nEdit\t编辑\r\n");
        fs::write(&cache_file, init.as_bytes()).expect("write initial cache");

        {
            let mut cache = OCR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            cache.load_dir(&dir);
            assert_eq!(cache.lookup("  FILE "), Some("文件(校对)".to_string()));
            assert_eq!(cache.lookup("edit"), Some("编辑".to_string()));

            // 锁定条目不允许被普通写入覆盖
            cache.put_many([("File", "档案")].into_iter()).unwrap();
            assert_eq!(cache.lookup("File"), Some("文件(校对)".to_string()));

            // 非锁定条目允许追加写入并落盘
            cache.put_many([("Settings", "设置")].into_iter()).unwrap();
            assert_eq!(cache.lookup("SETTINGS"), Some("设置".to_string()));
        }

        // 清空内存后从磁盘重新加载验证持久化
        {
            let mut cache = OCR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            cache.clear();
            cache.inited = false;
            cache.load_dir(&dir);
            assert_eq!(cache.lookup("File"), Some("文件(校对)".to_string()));
            assert_eq!(cache.lookup("Settings"), Some("设置".to_string()));
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
