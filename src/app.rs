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
