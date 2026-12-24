use super::{cache::CacheSession, clean_zh_for_overlay, TextBlock, Token, Translator};
use crate::core::{log::log_write, FY_CHAIN_NO_DICT, FY_CHAIN_PREFER_BAIDU, FY_EN2ZH};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    thread,
};

pub(super) fn translate_blocks(
    blks: &mut [TextBlock],
    translator: &Translator<'_>,
    cache_dir: &str,
    token: &Token,
) {
    if blks.is_empty() || token.cancelled() {
        return;
    }
    let cache = CacheSession::open(cache_dir);

    let mut miss = Vec::new();
    let mut active = 0usize;
    let mut skipped = 0usize;
    for (i, b) in blks.iter_mut().enumerate() {
        if b.skip_translate {
            skipped += 1;
            continue;
        }
        active += 1;
        if let Some(cached) = cache.lookup(&b.en) {
            b.zh = cached;
        } else {
            miss.push(i);
        }
    }

    if active == 0 {
        log_write(
            "OCR",
            &format!("识别到 {skipped} 块均非英文（中文/数字/符号），已全部跳过"),
        );
        return;
    }
    if miss.is_empty() {
        log_write(
            "OCR",
            &format!("英文 {active} 块全部命中本地记忆库（跳过非英文 {skipped} 块），零网络请求"),
        );
        return;
    }
    if miss.len() < active || skipped > 0 {
        log_write(
            "OCR",
            &format!(
                "英文 {active} 块（记忆库命中 {}，待联网 {}），跳过非英文 {skipped} 块",
                active - miss.len(),
                miss.len()
            ),
        );
    }

    let flags = FY_CHAIN_NO_DICT | FY_CHAIN_PREFER_BAIDU;

    if miss.len() > 1 {
        let joined: String = miss
            .iter()
            .map(|&idx| blks[idx].en.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if let Ok(res) = translator.translate_task(&joined, FY_EN2ZH, flags, token) {
            let body = res.text.trim_end_matches(['\r', '\n']);
            let lines: Vec<&str> = if body.is_empty() {
                Vec::new()
            } else {
                body.split('\n').map(|s| s.trim_end_matches('\r')).collect()
            };
            if lines.len() == miss.len() {
                for (&bi, &zh_line) in miss.iter().zip(lines.iter()) {
                    blks[bi].zh = zh_line.to_string();
                }
                cache.put_many(
                    miss.iter()
                        .map(|&i| (blks[i].en.as_str(), blks[i].zh.as_str())),
                );
                return;
            }
        }
    }

    if token.cancelled() {
        return;
    }
    // 单块或批量行数未对齐：最多 4 线程并发逐块请求
    let next_pos = AtomicUsize::new(0);
    let results: Vec<Mutex<Option<String>>> = (0..miss.len()).map(|_| Mutex::new(None)).collect();
    let n_threads = miss.len().min(4);

    thread::scope(|s| {
        for _ in 0..n_threads {
            s.spawn(|| loop {
                let pos = next_pos.fetch_add(1, Ordering::Relaxed);
                if token.cancelled() || pos >= miss.len() {
                    break;
                }
                let bi = miss[pos];
                let en = &blks[bi].en;
                let single_line = blks[bi].n_lines <= 1;
                let translated = translator
                    .translate_task(en, FY_EN2ZH, flags, token)
                    .ok()
                    .map(|r| clean_zh_for_overlay(&r.text, single_line));
                *results[pos].lock().unwrap_or_else(|e| e.into_inner()) = translated;
            });
        }
    });

    if token.cancelled() {
        return;
    }
    for (pos, &bi) in miss.iter().enumerate() {
        if let Some(zh) = results[pos]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            blks[bi].zh = zh;
        } else {
            // 网络失败时仅在本次显示原文，后续请求仍可重试。
            blks[bi].zh = blks[bi].en.clone();
        }
    }
    cache.put_many(
        miss.iter()
            .map(|&i| (blks[i].en.as_str(), blks[i].zh.as_str())),
    );
}
