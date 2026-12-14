//! 后台任务仅向主窗口发送编号。载荷由收件箱持有，消费一次或在退出时释放。
use super::win32_ui::{PostMessageW, HWND, LPARAM, UINT, WPARAM};
use std::{
    any::Any,
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

#[derive(Default)]
struct Inbox {
    next: LPARAM,
    closed: bool,
    pending: HashMap<(UINT, WPARAM, LPARAM), Box<dyn Any + Send>>,
}

impl Inbox {
    fn send<T: Send + 'static>(
        &mut self,
        msg: UINT,
        wp: WPARAM,
        value: T,
        notify: impl FnOnce(LPARAM) -> bool,
    ) -> bool {
        if self.closed {
            return false;
        }
        self.next = self.next.checked_add(1).expect("message id exhausted");
        let key = (msg, wp, self.next);
        self.pending.insert(key, Box::new(value));
        if notify(self.next) {
            return true;
        }
        self.pending.remove(&key);
        false
    }

    fn take<T: 'static>(&mut self, msg: UINT, wp: WPARAM, id: LPARAM) -> Option<Box<T>> {
        let key = (msg, wp, id);
        if !self.pending.get(&key)?.is::<T>() {
            return None;
        }
        self.pending.remove(&key)?.downcast().ok()
    }

    fn close(&mut self) {
        self.closed = true;
        self.pending.clear();
    }
}

static INBOX: LazyLock<Mutex<Inbox>> = LazyLock::new(Default::default);

pub fn post<T: Send + 'static>(window: usize, msg: UINT, wp: WPARAM, value: T) {
    // PostMessageW 异步入队，不会同步调用接收窗口。
    let sent = INBOX
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .send(msg, wp, value, |id| {
            window != 0 && unsafe { PostMessageW(window as HWND, msg, wp, id) != 0 }
        });
    if !sent {
        crate::core::log::log_write("消息", &format!("主窗口未接收消息 {msg}"));
    }
}

pub fn take<T: 'static>(msg: UINT, wp: WPARAM, id: LPARAM) -> Option<Box<T>> {
    INBOX
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take(msg, wp, id)
}

// 任务完成与 UI 收到消息之间仍可取消。
struct Completed<T>(crate::runtime::Token, T);

pub fn post_task<T: Send + 'static>(
    token: crate::runtime::Token,
    window: usize,
    msg: UINT,
    wp: WPARAM,
    value: T,
) {
    if !token.cancelled() {
        post(window, msg, wp, Completed(token, value));
    }
}

pub fn take_task<T: 'static>(msg: UINT, wp: WPARAM, id: LPARAM) -> Option<T> {
    let Completed(token, value) = *take::<Completed<T>>(msg, wp, id)?;
    (!token.cancelled()).then_some(value)
}

pub fn close() {
    INBOX.lock().unwrap_or_else(|e| e.into_inner()).close();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn failed_post_and_shutdown_release_payloads() {
        let mut inbox = Inbox::default();
        let value = Arc::new(1);
        assert!(!inbox.send(1, 0, value.clone(), |_| false));
        assert_eq!(Arc::strong_count(&value), 1);
        assert!(inbox.send(1, 0, value.clone(), |_| true));
        inbox.close();
        assert!(!inbox.send(1, 0, value.clone(), |_| true));
        assert_eq!(Arc::strong_count(&value), 1);
    }
    #[test]
    fn only_matching_message_can_consume_once() {
        let mut inbox = Inbox::default();
        let mut id = 0;
        inbox.send(1, 3, 42u32, |n| {
            id = n;
            true
        });
        assert!(inbox.take::<u32>(2, 3, id).is_none());
        assert!(inbox.take::<u32>(1, 2, id).is_none());
        assert!(inbox.take::<String>(1, 3, id).is_none());
        assert_eq!(inbox.take::<u32>(1, 3, id).as_deref(), Some(&42));
        assert!(inbox.take::<u32>(1, 3, id).is_none());
    }

    #[test]
    fn cancellation_after_post_discards_payload() {
        let token = crate::runtime::Token::default();
        let mut id = 0;
        INBOX
            .lock()
            .unwrap()
            .send(8, 7, Completed(token.clone(), 42u32), |n| {
                id = n;
                true
            });
        token.cancel();
        assert!(take_task::<u32>(8, 7, id).is_none());
        assert!(!INBOX.lock().unwrap().pending.contains_key(&(8, 7, id)));
    }
}
