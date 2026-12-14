//! 同目录暂存。所有写入和校验成功后才替换目标，失败保留旧文件。
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

struct Pending(PathBuf);
impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(super) fn replace<T>(
    dest: &Path,
    write: impl FnOnce(&mut File) -> io::Result<T>,
) -> io::Result<T> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let name = dest
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "缺少文件名"))?;
    let (pending, mut file) = loop {
        let mut tmp = name.to_owned();
        tmp.push(format!(
            ".{}.{}.tmp",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let path = dest.with_file_name(tmp);
        match File::create_new(&path) {
            Ok(f) => break (Pending(path), f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = write(&mut file).and_then(|v| {
        file.sync_all()?;
        Ok(v)
    });
    drop(file);
    let value = result?;
    fs::rename(&pending.0, dest)?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn short_write_keeps_previous_file_and_cleans_up() {
        let dir = std::env::temp_dir().join(format!("kuaiyi-atomic-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("配置");
        fs::write(&path, b"old").unwrap();
        let fail: io::Result<()> = replace(&path, |f| {
            f.write_all(b"partial")?;
            Err(io::Error::other("simulated failure"))
        });
        assert!(fail.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        replace(&path, |f| f.write_all(b"new")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
