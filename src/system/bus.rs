//! The two buses of the system. One thread for each of them hears the news and asks the questions, one after the other: a program
//! that does not answer holds back neither the bar nor its drawing.
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use zbus::blocking::{connection::Builder, Connection, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};
use zbus::Message;

pub type Map = HashMap<String, OwnedValue>;
pub enum Work {
    News(Message),
    Do(Box<dyn FnOnce(&Connection) + Send>),
}
/// Where questions for a bus are left.
#[derive(Clone)]
pub struct Bus(Sender<Work>);
impl Bus {
    pub fn new() -> (Bus, Receiver<Work>) {
        let (to, line) = channel();
        (Bus(to), line)
    }
    pub fn ask(&self, f: impl FnOnce(&Connection) + Send + 'static) {
        let _ = self.0.send(Work::Do(Box::new(f)));
    }
    /// An order without an answer; what it changes is told as news.
    pub fn call<A: zbus::export::serde::Serialize + zbus::zvariant::DynamicType + Send + 'static>(&self, to: &str, path: &str, face: &str, word: &str, with: A) {
        let (to, path, face, word) = (to.to_string(), path.to_string(), face.to_string(), word.to_string());
        self.ask(move |c| if let Err(e) = c.call_method(Some(&*to), &*path, Some(&*face), &*word, &with) { eprintln!("{word}: {}", crate::reason(&e)) })
    }
    pub fn set(&self, to: &str, path: &str, face: &str, name: &str, value: impl Into<Value<'static>>) {
        let Ok(value) = OwnedValue::try_from(value.into()) else { return };
        self.call(to, path, "org.freedesktop.DBus.Properties", "Set", (face.to_string(), name.to_string(), value))
    }
    /// Connects, then gives every signal that answers one of these rules to the one who works.
    pub fn listen(&self, build: zbus::Result<Builder<'static>>, rules: &[&str]) -> zbus::Result<Connection> {
        let c = build?.method_timeout(Duration::from_secs(3)).max_queued(1024).build()?;
        for r in rules {
            c.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "AddMatch", r)?;
        }
        let (all, to) = (MessageIterator::from(&c), self.0.clone());
        std::thread::Builder::new().stack_size(256 << 10).spawn(move || {
            for m in all.map_while(Result::ok).filter(|m| m.message_type() == zbus::message::Type::Signal) {
                if to.send(Work::News(m)).is_err() {
                    break;
                }
            }
        }).map_err(|e| zbus::Error::InputOutput(e.into()))?;
        Ok(c)
    }
}

pub fn everything(c: &Connection, to: &str, path: &str, face: &str) -> Option<Map> {
    c.call_method(Some(to), path, Some("org.freedesktop.DBus.Properties"), "GetAll", &face).ok()?.body().deserialize().ok()
}
/// What stands inside, whatever it is wrapped in.
fn bare<'a>(v: &'a Value<'a>) -> &'a Value<'a> {
    if let Value::Value(v) = v { bare(v) } else { v }
}
pub trait Read {
    fn text(&self, k: &str) -> String;
    fn number(&self, k: &str) -> f64;
    fn yes(&self, k: &str) -> bool;
}
pub fn text(v: &Value) -> String {
    match bare(v) { Value::Str(s) => s.to_string(), Value::ObjectPath(p) => p.to_string(), _ => String::new() }
}
pub fn number(v: &Value) -> Option<f64> {
    Some(match bare(v) {
        Value::U8(n) => *n as f64,
        Value::I16(n) => *n as f64,
        Value::U16(n) => *n as f64,
        Value::I32(n) => *n as f64,
        Value::U32(n) => *n as f64,
        Value::I64(n) => *n as f64,
        Value::U64(n) => *n as f64,
        Value::F64(n) => *n,
        _ => return None,
    })
}
impl Read for Map {
    fn text(&self, k: &str) -> String {
        self.get(k).map_or(String::new(), |v| text(v))
    }
    fn number(&self, k: &str) -> f64 {
        self.get(k).and_then(|v| number(v)).unwrap_or(0.0)
    }
    fn yes(&self, k: &str) -> bool {
        self.get(k).is_some_and(|v| matches!(bare(v), Value::Bool(true)))
    }
}
