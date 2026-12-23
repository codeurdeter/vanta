//! What the battery says about itself, one "name=value" per line, and between which levels it charges.
use std::path::Path;

const FACTS: [&str; 10] = ["status", "cycle_count", "voltage_now", "current_now", "power_now", "model_name", "manufacturer", "technology", LOW, HIGH];
const LOW: &str = "charge_control_start_threshold";
const HIGH: &str = "charge_control_end_threshold";

pub fn run(dir: &Path, low: &str, high: &str) -> Result<String, String> {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok().map(|v| v.trim().to_string());
    if low.is_empty() {
        let mut said: Vec<String> = FACTS.iter().filter_map(|f| Some(format!("{f}={}", read(f)?))).collect();
        if rustix::fs::access(dir.join(HIGH), rustix::fs::Access::WRITE_OK).is_ok() {
            said.push("writable=1".into())
        }
        return Ok(said.join("\n"));
    }
    let level = |t: &str| t.parse::<u8>().ok().filter(|v| (1..=100).contains(v));
    let (Some(from), Some(to), Some(now)) = (level(low), level(high), read(HIGH).and_then(|v| v.parse::<u8>().ok())) else { return Err("battery FOLDER LOW HIGH".into()) };
    // The end goes up before the start and down after it, so that the pair is always valid.
    let steps = if to >= now { [(HIGH, to), (LOW, from)] } else { [(LOW, from), (HIGH, to)] };
    for (name, v) in steps {
        std::fs::write(dir.join(name), v.to_string()).map_err(|e| format!("{name}: {e}"))?
    }
    Ok(String::new())
}
