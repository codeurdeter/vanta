//! What makes the bar go round: it sleeps until something happens (the screen, the compositor, a thread, a moment that has
//! come), and nothing in it ever waits for an answer.
use rustix::event::{eventfd, poll, EventfdFlags, PollFd, PollFlags};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

/// Something to do in the bar, sent by a thread.
pub type Task<B> = Box<dyn FnOnce(&mut B) + Send>;
pub struct Mail<B> {
    line: mpsc::Sender<Task<B>>,
    bell: Arc<OwnedFd>,
}
impl<B> Clone for Mail<B> {
    fn clone(&self) -> Self {
        Mail { line: self.line.clone(), bell: self.bell.clone() }
    }
}
impl<B: 'static> Mail<B> {
    /// False once the bar is gone.
    pub fn send(&self, f: impl FnOnce(&mut B) + Send + 'static) -> bool {
        let ok = self.line.send(Box::new(f)).is_ok();
        let _ = rustix::io::write(&*self.bell, &1u64.to_ne_bytes());
        ok
    }
    /// `work` in a thread of its own, then `done` in the bar with what it found.
    pub fn job<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(&mut B, T) + Send + 'static) {
        let mail = self.clone();
        let _ = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
            let found = work();
            mail.send(move |b| done(b, found))
        });
    }
}
pub struct Post<B> {
    pub mail: Mail<B>,
    line: mpsc::Receiver<Task<B>>,
}
impl<B: 'static> Post<B> {
    pub fn open() -> std::io::Result<Self> {
        let (to, line) = mpsc::channel();
        let bell = Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?);
        Ok(Post { mail: Mail { line: to, bell }, line })
    }
    pub fn take(&self) -> Vec<Task<B>> {
        let _ = rustix::io::read(&*self.mail.bell, &mut [0; 8]);
        self.line.try_iter().collect()
    }
}

/// Moments to come, one for each name.
pub struct Clock<T>(Vec<(T, Instant)>);
impl<T: PartialEq + Copy> Default for Clock<T> {
    fn default() -> Self {
        Clock(Vec::new())
    }
}
impl<T: PartialEq + Copy> Clock<T> {
    /// From now on, whatever was planned under this name.
    pub fn restart(&mut self, name: T, ms: u64) {
        self.stop(name);
        self.0.push((name, Instant::now() + Duration::from_millis(ms)))
    }
    /// Only if it is not planned already.
    pub fn start(&mut self, name: T, ms: u64) {
        if !self.on(name) {
            self.restart(name, ms)
        }
    }
    pub fn stop(&mut self, name: T) {
        self.0.retain(|t| t.0 != name)
    }
    pub fn on(&self, name: T) -> bool {
        self.0.iter().any(|t| t.0 == name)
    }
    pub fn next(&self) -> Option<Instant> {
        self.0.iter().map(|t| t.1).min()
    }
    /// The first one whose moment has come.
    pub fn due(&mut self) -> Option<T> {
        let now = Instant::now();
        let n = (0..self.0.len()).filter(|n| self.0[*n].1 <= now).min_by_key(|n| self.0[*n].1)?;
        Some(self.0.remove(n).0)
    }
}

type Answer<B> = Box<dyn FnOnce(&mut B, &str)>;
struct Asked<B> {
    line: UnixStream,
    text: Vec<u8>,
    done: Answer<B>,
    since: Instant,
}
/// The compositor: what it says, what it is asked. It closes the line after each answer, and answers in the order it was asked.
pub struct Hypr<B> {
    folder: String,
    news: Option<UnixStream>,
    rest: Vec<u8>,
    asked: VecDeque<Asked<B>>,
}
impl<B> Hypr<B> {
    pub fn open() -> Self {
        let folder = format!("{}/hypr/{}", crate::env("XDG_RUNTIME_DIR").unwrap_or_default(), crate::env("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default());
        let mut h = Hypr { folder, news: None, rest: Vec::new(), asked: VecDeque::new() };
        h.listen();
        h
    }
    /// True when it hears the news of the compositor, or hears them again.
    pub fn listen(&mut self) -> bool {
        if self.news.is_none() {
            self.news = UnixStream::connect(format!("{}/.socket2.sock", self.folder)).ok().filter(|s| s.set_nonblocking(true).is_ok());
            self.rest.clear()
        }
        self.news.is_some()
    }
    pub fn ask(&mut self, words: &str, done: impl FnOnce(&mut B, &str) + 'static) {
        let line = UnixStream::connect(format!("{}/.socket.sock", self.folder)).and_then(|mut l| {
            l.write_all(words.as_bytes())?;
            l.set_nonblocking(true)?;
            Ok(l)
        });
        match line {
            Ok(line) => self.asked.push_back(Asked { line, text: Vec::new(), done: Box::new(done), since: Instant::now() }),
            Err(e) => eprintln!("Hyprland: {e}"),
        }
    }
    /// One line for each piece of news.
    pub fn news(&mut self) -> Vec<String> {
        let Some(line) = &mut self.news else { return Vec::new() };
        let mut part = [0; 8192];
        loop {
            match line.read(&mut part) {
                Ok(n) if n > 0 => self.rest.extend(&part[..n]),
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock) => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                _ => {
                    self.news = None;
                    break;
                }
            }
        }
        let Some(end) = self.rest.iter().rposition(|b| *b == b'\n') else { return Vec::new() };
        let whole: Vec<u8> = self.rest.drain(..=end).collect();
        String::from_utf8_lossy(&whole).lines().map(str::to_string).collect()
    }
    /// The answers that are complete, in the order of the questions.
    pub fn answers(&mut self) -> Vec<(Answer<B>, String)> {
        let mut out = Vec::new();
        let mut part = [0; 65536];
        while let Some(a) = self.asked.front_mut() {
            let ended = loop {
                match a.line.read(&mut part) {
                    Ok(0) => break true,
                    Ok(n) => a.text.extend(&part[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break false,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break true,
                }
            };
            // (one that never answers does not hold the others back)
            if !ended && a.since.elapsed() < Duration::from_secs(5) {
                break;
            }
            let a = self.asked.pop_front().unwrap();
            if ended {
                out.push((a.done, String::from_utf8_lossy(&a.text).into_owned()))
            }
        }
        out
    }
}

/// From now on this thread answers before every other program, like the compositor. What it starts, threads and programs, has its
/// ordinary priority again. False: not allowed to.
pub fn come_first() -> bool {
    let first = libc::sched_param { sched_priority: 1 };
    unsafe { libc::sched_setscheduler(0, libc::SCHED_RR | libc::SCHED_RESET_ON_FORK, &first) == 0 }
}
/// Sleeps until one of these speaks or until `next`. Says whether the screen has something to say.
pub fn wait<B: 'static>(screen: impl AsFd, hypr: &Hypr<B>, post: &Post<B>, next: Option<Instant>) -> bool {
    let mut all = vec![PollFd::new(&screen, PollFlags::IN), PollFd::new(&*post.mail.bell, PollFlags::IN)];
    if let Some(n) = &hypr.news {
        all.push(PollFd::new(n, PollFlags::IN))
    }
    if let Some(a) = hypr.asked.front() {
        all.push(PollFd::new(&a.line, PollFlags::IN))
    }
    let left = next.map(|t| t.saturating_duration_since(Instant::now())).map(|d| rustix::time::Timespec { tv_sec: d.as_secs() as i64, tv_nsec: d.subsec_nanos() as i64 });
    let _ = poll(&mut all, left.as_ref());
    !all[0].revents().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moments_come_in_their_order() {
        let mut c = Clock::default();
        c.restart("late", 10_000);
        c.restart("b", 2);
        c.restart("a", 1);
        c.start("a", 0);
        std::thread::sleep(Duration::from_millis(5));
        assert_eq!([c.due(), c.due(), c.due()], [Some("a"), Some("b"), None]);
        assert!(c.on("late") && c.next().is_some());
        c.stop("late");
        assert!(c.next().is_none());
    }
    #[test]
    fn a_thread_brings_its_answer() {
        let post = Post::<Vec<i32>>::open().unwrap();
        post.mail.job(|| 21 * 2, |b, n| b.push(n));
        let mut b = Vec::new();
        while b.is_empty() {
            post.take().into_iter().for_each(|f| f(&mut b));
            std::thread::sleep(Duration::from_millis(1))
        }
        assert_eq!(b, [42]);
    }
}
