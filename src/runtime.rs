//! 按任务类型隔离交互和大图任务。只保留同一窗口同类任务的最新版本。
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, LazyLock, Mutex, Weak,
    },
    thread,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    Main,
    Selection(usize),
    Image(usize),
    Lines(usize),
}

#[derive(Clone, Default)]
pub struct Token(Arc<AtomicBool>);

impl Token {
    pub fn cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
}

type Job = Box<dyn FnOnce(Token) + Send>;

#[derive(Default)]
struct Queue {
    waiting: VecDeque<(Key, Token, Job)>,
    // 弱引用一直覆盖到 UI 消费消息，关闭窗口时也能撤销已投递的结果。
    current: HashMap<Key, Weak<AtomicBool>>,
    closed: bool,
}

impl Queue {
    fn cancel(&mut self, key: Key) {
        if let Some(flag) = self.current.remove(&key).and_then(|w| w.upgrade()) {
            Token(flag).cancel();
        }
        self.waiting.retain(|(k, _, _)| *k != key);
    }

    fn enqueue(&mut self, key: Key, job: Job) -> bool {
        if self.closed {
            return false;
        }
        self.cancel(key);
        if self.waiting.len() >= 4 {
            return false;
        }
        self.current.retain(|_, t| t.strong_count() > 0);
        let token = Token::default();
        self.current.insert(key, Arc::downgrade(&token.0));
        self.waiting.push_back((key, token, job));
        true
    }

    fn close(&mut self) {
        self.closed = true;
        for (_, w) in self.current.drain() {
            if let Some(flag) = w.upgrade() {
                Token(flag).cancel();
            }
        }
        self.waiting.clear();
    }
}

#[derive(Default)]
struct Pool {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl Pool {
    fn start(name: &str, count: usize) -> Arc<Self> {
        let pool = Arc::new(Self::default());
        for i in 0..count {
            let worker = pool.clone();
            thread::Builder::new()
                .name(format!("{name}-{i}"))
                .spawn(move || worker.run())
                .expect("无法创建后台工作线程");
        }
        pool
    }

    fn run(&self) {
        loop {
            let (token, job) = {
                let queue = self.queue.lock().unwrap();
                let mut queue = self
                    .ready
                    .wait_while(queue, |q| !q.closed && q.waiting.is_empty())
                    .unwrap();
                let Some((_, token, job)) = queue.waiting.pop_front() else {
                    return;
                };
                (token, job)
            };
            if !token.cancelled() {
                job(token);
            }
        }
    }

    fn submit(&self, key: Key, job: Job) -> bool {
        let accepted = self.queue.lock().unwrap().enqueue(key, job);
        if accepted {
            self.ready.notify_one();
        }
        accepted
    }

    fn close(&self) {
        self.queue.lock().unwrap().close();
        self.ready.notify_all();
    }
}

// OCR 内部逐块兜底会再开至多四个短期线程，同一时刻仅执行一张图的翻译。
static TEXT: LazyLock<Arc<Pool>> = LazyLock::new(|| Pool::start("text", 2));
static IMAGE: LazyLock<Arc<Pool>> = LazyLock::new(|| Pool::start("image", 1));
static LINES: LazyLock<Arc<Pool>> = LazyLock::new(|| Pool::start("lines", 1));

fn pool(key: Key) -> &'static LazyLock<Arc<Pool>> {
    match key {
        Key::Main | Key::Selection(_) => &TEXT,
        Key::Image(_) => &IMAGE,
        Key::Lines(_) => &LINES,
    }
}

pub fn submit(key: Key, job: impl FnOnce(Token) + Send + 'static) -> bool {
    pool(key).submit(key, Box::new(job))
}

pub fn cancel(key: Key) {
    if let Some(p) = LazyLock::get(pool(key)) {
        p.queue.lock().unwrap().cancel(key);
    }
}

pub fn cancel_window(hwnd: usize) {
    for key in [Key::Image(hwnd), Key::Lines(hwnd), Key::Selection(hwnd)] {
        cancel(key);
    }
}

pub fn shutdown() {
    for pool in [&TEXT, &IMAGE, &LINES] {
        if let Some(p) = LazyLock::get(pool) {
            p.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_queue_replaces_only_same_key() {
        let mut q = Queue::default();
        for n in 1..=4 {
            assert!(q.enqueue(Key::Image(n), Box::new(|_| {})));
        }
        let first = q.waiting[0].1.clone();
        assert!(!q.enqueue(Key::Image(5), Box::new(|_| {})));
        assert!(q.enqueue(Key::Image(1), Box::new(|_| {})));
        assert!(first.cancelled());
        assert_eq!(q.waiting.len(), 4);
        assert_eq!(q.waiting[0].0, Key::Image(2));
        q.close();
        assert!(q.waiting.is_empty());
        assert!(!q.enqueue(Key::Main, Box::new(|_| {})));
    }

    #[test]
    fn worker_replaces_waiting_and_invalidates_running_and_delivered_jobs() {
        use std::{sync::mpsc, time::Duration};
        let p = Pool::start("test", 1);
        let (tx, rx) = mpsc::channel();
        let (go, wait) = mpsc::channel();
        let submit = |n, wait: Option<mpsc::Receiver<()>>| {
            let tx = tx.clone();
            assert!(p.submit(
                Key::Main,
                Box::new(move |t| {
                    tx.send((n, t)).unwrap();
                    if let Some(wait) = wait {
                        let _ = wait.recv();
                    }
                })
            ));
        };
        submit(1, Some(wait));
        let (_, first) = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        submit(2, None);
        submit(3, None);
        assert!(first.cancelled());
        go.send(()).unwrap();
        let (n, last) = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(n, 3);
        assert!(!last.cancelled());
        p.close();
        assert!(last.cancelled());
    }
}
