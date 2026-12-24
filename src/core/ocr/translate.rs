use super::{cache::CacheSession, clean_zh_for_overlay, TextBlock, Token, Translator};
use crate::core::{
    baidu::MAX_QUERY_BYTES, log::log_write, FY_CHAIN_NO_DICT, FY_CHAIN_PREFER_BAIDU, FY_EN2ZH,
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        OnceLock,
    },
    thread,
};

pub(super) fn translate_blocks(
    blks: &mut [TextBlock],
    translator: &Translator<'_>,
    cache_dir: &str,
    token: &Token,
) {
    let flags = FY_CHAIN_NO_DICT | FY_CHAIN_PREFER_BAIDU;
    translate_with(blks, cache_dir, token, &|text| {
        translator
            .translate_task(text, FY_EN2ZH, flags, token)
            .ok()
            .map(|res| res.text)
    });
}

type Request<'a> = dyn Fn(&str) -> Option<String> + Sync + 'a;

fn translate_with(blks: &mut [TextBlock], cache_dir: &str, token: &Token, request: &Request<'_>) {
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

    // 只合并原文完全相同的块，保留大小写和屏幕顺序。回填时复用译文，坐标不变。
    let mut repeated = Vec::new();
    let mut first = HashMap::new();
    miss.retain(|&i| {
        let src = first.entry(blks[i].en.as_str()).or_insert(i);
        if *src == i {
            return true;
        }
        repeated.push((i, *src));
        false
    });
    drop(first);

    let mut pending = miss.as_slice();
    while !pending.is_empty() {
        if token.cancelled() {
            return;
        }
        // 计算 UTF-8 原文与分隔符长度。单个超长段保持完整，沿用引擎回退链。
        let mut size = blks[pending[0]].en.len();
        let mut n = 1;
        while n < pending.len() {
            let next = size + 1 + blks[pending[n]].en.len();
            if next > MAX_QUERY_BYTES {
                break;
            }
            size = next;
            n += 1;
        }
        let (batch, rest) = pending.split_at(n);
        translate_batch(blks, batch, request, token);
        pending = rest;
    }
    if token.cancelled() {
        return;
    }
    for (i, src) in repeated {
        blks[i].zh = blks[src].zh.clone();
    }
    cache.put_many(
        miss.iter()
            .map(|&i| (blks[i].en.as_str(), blks[i].zh.as_str())),
    );
}

fn translate_batch(blks: &mut [TextBlock], batch: &[usize], request: &Request<'_>, token: &Token) {
    let single = |b: &TextBlock| {
        request(&b.en)
            .map(|s| clean_zh_for_overlay(&s, b.n_lines <= 1))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| b.en.clone())
    };
    if let &[i] = batch {
        blks[i].zh = single(&blks[i]);
        return;
    }
    let joined = batch
        .iter()
        .map(|&i| blks[i].en.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if let Some(body) = request(&joined) {
        let lines = body.trim_end_matches(['\r', '\n']).lines();
        if lines.clone().count() == batch.len() && lines.clone().all(|line| !line.trim().is_empty())
        {
            for (&i, line) in batch.iter().zip(lines) {
                blks[i].zh = line.to_owned();
            }
            return;
        }
    }
    if token.cancelled() {
        return;
    }

    // 仅重试未对齐或失败的这一批。不同线程按位置独占写入，仍按原顺序取出。
    let next = AtomicUsize::new(0);
    let results: Vec<OnceLock<String>> = (0..batch.len()).map(|_| OnceLock::new()).collect();
    thread::scope(|scope| {
        for _ in 0..batch.len().min(4) {
            scope.spawn(|| {
                while !token.cancelled() {
                    let pos = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&i) = batch.get(pos) else { break };
                    let _ = results[pos].set(single(&blks[i]));
                }
            });
        }
    });
    for (&i, result) in batch.iter().zip(results) {
        if let Some(zh) = result.into_inner() {
            blks[i].zh = zh;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn block(en: &str) -> TextBlock {
        TextBlock {
            x: 0,
            y: 0,
            w: 100,
            h: 20,
            n_lines: 1,
            line_h: 20,
            skip_translate: false,
            en: en.into(),
            zh: String::new(),
        }
    }

    #[test]
    fn dedup_respects_case_order_and_skipped_blocks() {
        let mut blocks = [block("Open"), block("关闭"), block("open"), block("Open")];
        blocks[1].skip_translate = true;
        let calls = AtomicUsize::new(0);
        translate_with(&mut blocks, "", &Token::default(), &|text| {
            calls.fetch_add(1, Ordering::Relaxed);
            assert_eq!(text, "Open\nopen");
            Some("打开\r\n开启\r\n".into())
        });
        assert_eq!(calls.into_inner(), 1);
        assert_eq!(
            blocks.each_ref().map(|b| b.zh.as_str()),
            ["打开", "", "开启", "打开"]
        );
    }

    #[test]
    fn split_uses_bytes_including_newlines_and_only_retries_bad_batch() {
        let long = "é".repeat(2998);
        let mut blocks = [block(&long), block("one"), block("two"), block("three")];
        let calls = Mutex::new(Vec::new());
        translate_with(&mut blocks, "", &Token::default(), &|text| {
            assert!(text.len() <= MAX_QUERY_BYTES);
            calls.lock().unwrap().push(text.len());
            Some(
                match text {
                    "two\nthree" => "缺一行",
                    "two" => "二",
                    "three" => "三",
                    _ => {
                        assert_eq!(text.len(), 6000);
                        "长句\n一"
                    }
                }
                .into(),
            )
        });
        let mut calls = calls.into_inner().unwrap();
        calls.sort_unstable();
        assert_eq!(calls, [3, 5, 9, 6000]);
        assert_eq!(
            blocks.each_ref().map(|b| b.zh.as_str()),
            ["长句", "一", "二", "三"]
        );
    }

    #[test]
    fn cancellation_stops_next_batch_and_fallback() {
        let mut blocks = [block(&"a".repeat(5998)), block("B"), block("C")];
        let token = Token::default();
        let calls = AtomicUsize::new(0);
        translate_with(&mut blocks, "", &token, &|_| {
            calls.fetch_add(1, Ordering::Relaxed);
            token.cancel();
            None
        });
        assert_eq!(calls.into_inner(), 1);
    }
}
