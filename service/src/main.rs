//! One line of JSON per event on standard output, one per order on standard input. It ends with the bar.
mod tray;
use serde_json::Value;
use std::io::{BufRead, Write};

pub fn tell(event: Value) {
    let mut out = std::io::stdout().lock();
    // The bar is gone: nothing left to do.
    if writeln!(out, "{event}").and_then(|_| out.flush()).is_err() {
        std::process::exit(0)
    }
}

fn main() {
    let tray = tray::Tray::default();
    if tray::x11_runs() {
        tray.start()
    }
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(order) = serde_json::from_str::<Value>(&line) else { continue };
        let n = |k: &str| order[k].as_i64().unwrap_or(0);
        match order["op"].as_str() {
            Some("x11") => tray.start(),
            Some("tray") => tray.click(n("id") as u32, n("button") as u8, n("x") as i16, n("y") as i16, n("times").clamp(1, 2)),
            _ => {}
        }
    }
}
