//! 主窗任务状态只由 UI 线程推进。队列令牌负责取消后台工作。
use kuaiyi_ng::core::translation::Translation;

#[derive(Default)]
pub(super) struct TranslationState {
    next: usize,
    active: Option<usize>,
}

impl TranslationState {
    pub fn start(&mut self) -> usize {
        self.next = self.next.wrapping_add(1);
        self.active = Some(self.next);
        self.next
    }

    pub fn cancel(&mut self) -> bool {
        self.active.take().is_some()
    }

    pub fn finish(&mut self, seq: usize) -> bool {
        if self.active != Some(seq) {
            return false;
        }
        self.active = None;
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CopyTrigger {
    InputDoubleClick,
    ResultDoubleClick,
    Shortcut,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum DailyAction<'a> {
    Translate,
    Copy(&'a str),
    None,
}

pub(super) fn daily_action<'a>(
    trigger: CopyTrigger,
    input: &str,
    last: Option<(&str, &'a str)>,
) -> DailyAction<'a> {
    let input = input.trim();
    match trigger {
        CopyTrigger::ResultDoubleClick => last
            .map(|(_, text)| DailyAction::Copy(text))
            .unwrap_or(DailyAction::None),
        CopyTrigger::Shortcut if last.is_some_and(|(source, _)| source == input || input.is_empty()) =>
        {
            DailyAction::Copy(last.expect("matched previous translation").1)
        }
        _ if !input.is_empty() => DailyAction::Translate,
        _ => DailyAction::None,
    }
}

pub(super) struct TransJobResult {
    pub seq: usize,
    pub result: Result<Translation, String>,
    pub to_en: bool,
    pub input_trimmed: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn daily_translation_keeps_full_text_and_checks_source_for_shortcut() {
        let input = "你好。再见！";
        let text = "Hello, everyone.\nGoodbye!";
        let last = Some((input, text));
        assert_eq!(daily_action(CopyTrigger::InputDoubleClick, input, last), DailyAction::Translate);
        assert_eq!(daily_action(CopyTrigger::Shortcut, input, last), DailyAction::Copy(text));
        assert_eq!(daily_action(CopyTrigger::Shortcut, "另一句话", last), DailyAction::Translate);
        assert_eq!(daily_action(CopyTrigger::ResultDoubleClick, "另一句话", last), DailyAction::Copy(text));
        assert_eq!(daily_action(CopyTrigger::ResultDoubleClick, input, None), DailyAction::None);
        assert_eq!(daily_action(CopyTrigger::Shortcut, " ", None), DailyAction::None);
    }

    #[test]
    fn only_active_request_can_finish_once() {
        let mut state = TranslationState::default();
        assert!(!state.cancel());
        let a = state.start();
        assert!(state.cancel());
        assert!(!state.finish(a));
        let b = state.start();
        let c = state.start();
        assert!(!state.finish(b));
        assert!(state.finish(c));
        assert!(!state.finish(c));
    }
}
