//! 同步翻译路由。每个调用独立返回译文和引擎，允许多个窗口并发请求。
use super::{
    ai::translate_ai, baidu::translate_baidu, bing::translate_bing_ex, clear_error, last_error,
    log::log_write, set_error, FY_CHAIN_NO_DICT, FY_CHAIN_PREFER_BAIDU,
};
use crate::runtime::Token;

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Engine {
    Ai,
    Baidu,
    Bing,
}
impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ai => "AI",
            Self::Baidu => "百度",
            Self::Bing => "必应",
        }
    }
}

#[derive(Debug)]
pub struct Translation {
    pub text: String,
    pub engine: Engine,
    pub failed_engines: Vec<Engine>,
}

impl Translation {
    pub fn display_text(&self) -> String {
        if self.engine == Engine::Bing && !self.failed_engines.is_empty() {
            let names = self
                .failed_engines
                .iter()
                .map(|e| e.name())
                .collect::<Vec<_>>()
                .join("、");
            format!("（{names}不可用，已用必应翻译）\n{}", self.text)
        } else {
            self.text.clone()
        }
    }
}

#[derive(Default)]
pub struct Translator<'a> {
    pub ai_url: &'a str,
    pub ai_key: &'a str,
    pub ai_model: &'a str,
    pub baidu_appid: &'a str,
    pub baidu_secret: &'a str,
    pub baidu_url: &'a str,
}

impl Translator<'_> {
    pub fn translate(&self, text: &str, mode: i32, flags: i32) -> Result<Translation, String> {
        self.translate_task(text, mode, flags, &Token::default())
    }
    pub fn translate_task(
        &self,
        text: &str,
        mode: i32,
        flags: i32,
        token: &Token,
    ) -> Result<Translation, String> {
        self.route(text, mode, flags, token, translate_bing_ex)
    }
    fn route(
        &self,
        utf8_text: &str,
        mode: i32,
        flags: i32,
        token: &Token,
        mut bing_fn: impl FnMut(&str, i32, bool) -> Option<String>,
    ) -> Result<Translation, String> {
        let Self {
            ai_url,
            ai_key,
            ai_model,
            baidu_appid,
            baidu_secret,
            baidu_url,
        } = *self;
        clear_error();
        if utf8_text.is_empty() {
            set_error("请输入要翻译的内容");
            return Err(last_error());
        }

        let has_ai = !ai_url.is_empty() && !ai_key.is_empty();
        let has_bd = !baidu_appid.is_empty() && !baidu_secret.is_empty();
        let prefer_bd = (flags & FY_CHAIN_PREFER_BAIDU) != 0;
        let no_dict = (flags & FY_CHAIN_NO_DICT) != 0;

        log_write(
            "链路",
            &format!(
                "开始 文本{}字节 mode={mode} AI={} 百度={} flags={flags}",
                utf8_text.len(),
                usize::from(has_ai),
                usize::from(has_bd)
            ),
        );

        let mut failed_engines = Vec::new();
        use Engine::{Ai, Baidu, Bing};
        let order = if prefer_bd {
            [Baidu, Bing, Ai]
        } else {
            [Ai, Baidu, Bing]
        };
        for engine in order {
            if token.cancelled() {
                return Err("已取消翻译".into());
            }
            if (engine == Ai && !has_ai) || (engine == Baidu && !has_bd) {
                continue;
            }
            clear_error();
            log_write("链路", &format!("{} 请求中", engine.name()));
            let response = match engine {
                Ai => translate_ai(utf8_text, mode, ai_url, ai_key, ai_model),
                Baidu => translate_baidu(utf8_text, mode, baidu_appid, baidu_secret, baidu_url),
                Bing => bing_fn(utf8_text, mode, no_dict),
            };
            if token.cancelled() {
                return Err("已取消翻译".into());
            }
            if let Some(text) = response {
                log_write(
                    "链路",
                    &format!("{} 成功 {}字节", engine.name(), text.len()),
                );
                return Ok(Translation {
                    text,
                    engine,
                    failed_engines,
                });
            }
            failed_engines.push(engine);
        }

        log_write("链路", "全部失败");
        let error = last_error();
        Err(if error.is_empty() {
            "翻译失败".into()
        } else {
            error
        })
    }
}
/// 多引擎回退链（支持控制 `FY_CHAIN_NO_DICT` 与 `FY_CHAIN_PREFER_BAIDU`）
#[allow(clippy::too_many_arguments)]
pub fn translate_chain_ex(
    utf8_text: &str,
    mode: i32,
    ai_url: &str,
    ai_key: &str,
    ai_model: &str,
    baidu_appid: &str,
    baidu_secret: &str,
    baidu_url: &str,
    flags: i32,
) -> Option<String> {
    Translator {
        ai_url,
        ai_key,
        ai_model,
        baidu_appid,
        baidu_secret,
        baidu_url,
    }
    .translate(utf8_text, mode, flags)
    .ok()
    .map(|r| r.display_text())
}

/// 多引擎回退链默认入口：`AI → 百度 → 必应`
#[allow(clippy::too_many_arguments)]
pub fn translate_chain(
    utf8_text: &str,
    mode: i32,
    ai_url: &str,
    ai_key: &str,
    ai_model: &str,
    baidu_appid: &str,
    baidu_secret: &str,
    baidu_url: &str,
) -> Option<String> {
    translate_chain_ex(
        utf8_text,
        mode,
        ai_url,
        ai_key,
        ai_model,
        baidu_appid,
        baidu_secret,
        baidu_url,
        0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::baidu::test_mock::{read_http_request, spawn_baidu_mock};
    use crate::core::FY_EN2ZH;
    use std::io::Write;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn test_chain_fallback_and_baidu_short_circuit() {
        let _guard = crate::core::TEST_GLOBAL_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // 1. Mock 百度成功时在 PREFER_BAIDU 模式下短路，不触及必应或 AI
        let (bd_url, bd_handle) = spawn_baidu_mock("ok_id", "ok_sec", 1);
        let res1 = Translator {
            ai_url: "",
            ai_key: "",
            ai_model: "",
            baidu_appid: "ok_id",
            baidu_secret: "ok_sec",
            baidu_url: &bd_url,
        }
        .route(
            "hello",
            FY_EN2ZH,
            FY_CHAIN_PREFER_BAIDU | FY_CHAIN_NO_DICT,
            &Token::default(),
            |_, _, _| unreachable!("should not fallback to bing"),
        );
        let res1 = res1.unwrap();
        assert_eq!(res1.text, "译文1\n译文2");
        assert_eq!(res1.engine, Engine::Baidu);
        bd_handle.join().expect("join baidu");

        // 2. Mock AI(401) + Mock 百度(52003) 均失败，回退至 stub 必应，前缀只标不可用引擎
        let ai_listener = TcpListener::bind("127.0.0.1:0").expect("bind ai");
        let ai_port = ai_listener.local_addr().expect("ai addr").port();
        let ai_handle = thread::spawn(move || {
            let (mut stream, _) = ai_listener.accept().expect("accept");
            let _ = read_http_request(&mut stream);
            let body = r#"{"error":{"message":"invalid_api_key"}}"#;
            let resp = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        });
        let (bd_fail_url, bd_fail_handle) = spawn_baidu_mock("good_id", "good_sec", 1);

        let res2 = Translator {
            ai_url: &format!("http://127.0.0.1:{ai_port}"),
            ai_key: "bad-key",
            ai_model: "deepseek-chat",
            baidu_appid: "wrong_id",
            baidu_secret: "wrong_sec",
            baidu_url: &bd_fail_url,
        }
        .route("hello", FY_EN2ZH, 0, &Token::default(), |_, _, no_dict| {
            assert!(!no_dict);
            Some("你好".to_string())
        })
        .expect("fallback result");

        assert_eq!(res2.engine, Engine::Bing);
        assert_eq!(res2.text, "你好");
        assert!(res2
            .display_text()
            .starts_with("（AI、百度不可用，已用必应翻译）\n你好"));

        ai_handle.join().expect("join ai");
        bd_fail_handle.join().expect("join bd fail");
    }

    #[test]
    fn concurrent_errors_belong_to_their_requests() {
        let _guard = crate::core::TEST_GLOBAL_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let barrier = std::sync::Barrier::new(2);
        thread::scope(|scope| {
            for label in ["主窗口", "截图"] {
                let barrier = &barrier;
                scope.spawn(move || {
                    let result = Translator::default().route(
                        label,
                        FY_EN2ZH,
                        0,
                        &Token::default(),
                        |_, _, _| {
                            set_error(label);
                            barrier.wait();
                            None
                        },
                    );
                    assert_eq!(result.unwrap_err(), label);
                });
            }
        });
    }

    #[test]
    fn new_request_does_not_inherit_previous_error() {
        let _guard = crate::core::TEST_GLOBAL_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let t = Translator::default();
        assert_eq!(
            t.translate("", FY_EN2ZH, 0).unwrap_err(),
            "请输入要翻译的内容"
        );
        assert_eq!(
            t.route("test", FY_EN2ZH, 0, &Token::default(), |_, _, _| None)
                .unwrap_err(),
            "翻译失败"
        );
    }

    #[test]
    fn cancelled_translation_skips_request_and_discards_late_response() {
        let _guard = crate::core::TEST_GLOBAL_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let t = Translator::default();
        let token = Token::default();
        let response = t.route("hello", FY_EN2ZH, 0, &token, |_, _, _| {
            token.cancel();
            Some("迟到的结果".into())
        });
        assert_eq!(response.unwrap_err(), "已取消翻译");
        assert!(t
            .route("hello", FY_EN2ZH, 0, &token, |_, _, _| panic!("cancelled"))
            .is_err());
    }
}
