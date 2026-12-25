//! The sound of the system, in the words of PulseAudio (PipeWire speaks them too): what plays, where it goes, how loud.
use super::bar::Bar;
use super::core::Mail;
use super::find::Stream;
use pulseaudio::protocol as p;
use std::ffi::{CStr, CString};
use std::io::{BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where sound goes, or a microphone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub id: u32,
    pub name: String,
    pub label: String,
    pub short: String,
    pub volume: f64,
    pub muted: bool,
    pub channels: usize,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    sinks: Vec<Place>,
    sources: Vec<Place>,
    sink: String,
    source: String,
    streams: Vec<Stream>,
}
type Line = Arc<Mutex<Option<(UnixStream, u16)>>>;
#[derive(Default)]
pub struct Sounds {
    now: Told,
    line: Line,
    ready: bool,
    before_sink: String,
    before_source: String,
}

fn is_blue(name: &str) -> bool {
    name.starts_with("bluez_")
}

fn fallback_place(list: &[Place], preferred: &str, sink: bool) -> Option<String> {
    if !preferred.is_empty() && list.iter().any(|p| p.name == preferred) {
        return Some(preferred.to_string());
    }
    if let Some(bt) = list.iter().find(|p| is_blue(&p.name)) {
        return Some(bt.name.clone());
    }
    if sink {
        if let Some(built_in) = list.iter().find(|p| {
            let n = p.name.to_lowercase();
            !is_blue(&p.name) && !n.contains("hdmi") && !n.contains("displayport")
        }) {
            return Some(built_in.name.clone());
        }
    }
    list.iter().find(|p| !is_blue(&p.name)).or_else(|| list.first()).map(|p| p.name.clone())
}

fn plan_switch(was: &Told, told: &Told, ready: &mut bool, before_sink: &mut String, before_source: &mut String) -> (Option<String>, Option<String>) {
    if told.sinks.is_empty() && told.sources.is_empty() {
        *ready = false;
        return (None, None);
    }
    let remember_non_blue = |list: &[Place], current: &str, slot: &mut String, sink: bool| {
        if !current.is_empty() && !is_blue(current) && list.iter().any(|p| p.name == current) {
            *slot = current.to_string();
        } else if slot.is_empty() || !list.iter().any(|p| p.name == *slot) {
            if let Some(fb) = list
                .iter()
                .find(|p| {
                    let n = p.name.to_lowercase();
                    !is_blue(&p.name) && (!sink || (!n.contains("hdmi") && !n.contains("displayport")))
                })
                .or_else(|| list.iter().find(|p| !is_blue(&p.name)))
            {
                *slot = fb.name.clone();
            }
        }
    };
    if !*ready {
        *ready = true;
        remember_non_blue(&told.sinks, &told.sink, before_sink, true);
        remember_non_blue(&told.sources, &told.source, before_source, false);
        let fix_sink = (is_blue(&told.sink) && !told.sinks.iter().any(|s| s.name == told.sink))
            .then(|| fallback_place(&told.sinks, before_sink, true))
            .flatten();
        let fix_source = (is_blue(&told.source) && !told.sources.iter().any(|s| s.name == told.source))
            .then(|| fallback_place(&told.sources, before_source, false))
            .flatten();
        return (fix_sink, fix_source);
    }

    let added_blue = told.sinks.iter().find(|s| is_blue(&s.name) && !was.sinks.iter().any(|w| w.name == s.name));
    let next_sink = if let Some(bt) = added_blue {
        if !was.sink.is_empty() && !is_blue(&was.sink) && told.sinks.iter().any(|s| s.name == was.sink) {
            *before_sink = was.sink.clone();
        } else {
            remember_non_blue(&told.sinks, &told.sink, before_sink, true);
        }
        Some(bt.name.clone())
    } else if (is_blue(&was.sink) && !told.sinks.iter().any(|s| s.name == was.sink))
        || (is_blue(&told.sink) && !told.sinks.iter().any(|s| s.name == told.sink))
    {
        fallback_place(&told.sinks, before_sink, true)
    } else {
        remember_non_blue(&told.sinks, &told.sink, before_sink, true);
        None
    };

    let next_source = if (is_blue(&was.source) && !told.sources.iter().any(|s| s.name == was.source))
        || (is_blue(&told.source) && !told.sources.iter().any(|s| s.name == told.source))
    {
        fallback_place(&told.sources, before_source, false)
    } else {
        remember_non_blue(&told.sources, &told.source, before_source, false);
        None
    };

    (next_sink, next_source)
}

fn text(s: &Option<CString>) -> String {
    s.as_ref().map_or(String::new(), |s| s.to_string_lossy().into_owned())
}
fn word(props: &p::Props, key: &CStr) -> String {
    props.get_bytes(key).map_or(String::new(), |b| String::from_utf8_lossy(b).trim_end_matches('\0').to_string())
}
/// The volume as the sliders show it.
fn loud(v: &p::ChannelVolume) -> f64 {
    let all = v.channels();
    if all.is_empty() { 0.0 } else { all.iter().map(|c| c.as_u32() as f64).sum::<f64>() / all.len() as f64 / 65536.0 }
}
fn level(volume: f64, channels: usize) -> p::ChannelVolume {
    let mut v = p::ChannelVolume::empty();
    (0..channels.clamp(1, 32)).for_each(|_| v.push(p::Volume::from_u32_clamped((volume.clamp(0.0, 1.5) * 65536.0).round() as u32)));
    v
}

impl Sounds {
    pub fn open(mail: &Mail<Bar>) -> Self {
        let line = Line::default();
        let (own, mail) = (line.clone(), mail.clone());
        let _ = std::thread::Builder::new().stack_size(512 << 10).spawn(move || loop {
            if let Err(e) = listen(&mail, &own) {
                eprintln!("sound: {e}")
            }
            *own.lock().unwrap() = None;
            if !mail.send(|b| b.sounds_told(Told::default())) {
                return;
            }
            std::thread::sleep(Duration::from_secs(3))
        });
        Sounds { now: Told::default(), line, ready: false, before_sink: String::new(), before_source: String::new() }
    }
    fn say(&self, c: p::Command) {
        if let Some((line, version)) = self.line.lock().unwrap().as_mut() {
            // The number of an order whose answer says nothing new.
            if let Err(e) = p::write_command_message(line, 9, &c, *version) {
                eprintln!("sound: {e}")
            }
        }
    }
    pub fn sinks(&self) -> &[Place] {
        &self.now.sinks
    }
    pub fn sources(&self) -> &[Place] {
        &self.now.sources
    }
    pub fn sink(&self) -> Option<&Place> {
        self.now.sinks.iter().find(|s| s.name == self.now.sink)
    }
    pub fn source(&self) -> Option<&Place> {
        self.now.sources.iter().find(|s| s.name == self.now.source)
    }
    /// The volume of where sound goes, from 0 to 1, and whether it is silent.
    pub fn main(&self) -> Option<(f64, bool)> {
        self.sink().map(|s| (s.volume, s.muted))
    }
    pub fn muted(&self) -> bool {
        self.sink().is_some_and(|s| s.muted)
    }
    pub fn mute_main(&mut self) {
        if let Some((id, on)) = self.sink().map(|s| (s.id, !s.muted)) {
            self.set(id, true, None, Some(on))
        }
    }
    pub fn set_main(&mut self, volume: f64) {
        if let Some(id) = self.sink().map(|s| s.id) {
            self.set(id, true, Some(volume), Some(false))
        }
    }
    /// A place (`sink`: where sound goes, otherwise a microphone). What is shown changes at once.
    pub fn set(&mut self, id: u32, sink: bool, volume: Option<f64>, muted: Option<bool>) {
        let all = if sink { &mut self.now.sinks } else { &mut self.now.sources };
        let Some(s) = all.iter_mut().find(|s| s.id == id) else { return };
        let (was, channels) = (s.muted, s.channels);
        (s.volume, s.muted) = (volume.unwrap_or(s.volume), muted.unwrap_or(s.muted));
        if let Some(m) = muted.filter(|m| *m != was) {
            let to = p::SetDeviceMuteParams { device_index: Some(id), device_name: None, mute: m };
            self.say(if sink { p::Command::SetSinkMute(to) } else { p::Command::SetSourceMute(to) })
        }
        if let Some(v) = volume {
            let to = p::SetDeviceVolumeParams { device_index: Some(id), device_name: None, volume: level(v, channels) };
            self.say(if sink { p::Command::SetSinkVolume(to) } else { p::Command::SetSourceVolume(to) })
        }
    }
    pub fn choose(&mut self, name: &str, sink: bool) {
        let Ok(c) = CString::new(name) else { return };
        if sink {
            if !is_blue(name) {
                self.before_sink = name.into();
            }
            let id = self.now.sinks.iter().find(|s| s.name == name).map(|s| s.id);
            self.now.sink = name.into();
            self.say(p::Command::SetDefaultSink(c.clone()));
            for s in &self.now.streams {
                self.say(p::Command::MoveSinkInput(p::MoveStreamParams {
                    index: Some(s.id),
                    device_index: id,
                    device_name: id.is_none().then(|| c.clone()),
                }));
            }
        } else {
            if !is_blue(name) {
                self.before_source = name.into();
            }
            self.now.source = name.into();
            self.say(p::Command::SetDefaultSource(c));
        }
    }
    pub fn stream(&self, s: &Stream, volume: Option<f64>, muted: Option<bool>) {
        if let Some(m) = muted {
            self.say(p::Command::SetSinkInputMute(p::SetStreamMuteParams { index: s.id, mute: m }))
        }
        if let Some(v) = volume {
            self.say(p::Command::SetSinkInputVolume(p::SetStreamVolumeParams { index: s.id, volume: level(v, s.channels) }))
        }
    }
}
impl Bar {
    fn sounds_told(&mut self, told: Told) {
        if told == self.sounds.now && self.sounds.ready {
            return;
        }
        let (to_sink, to_source) = plan_switch(
            &self.sounds.now,
            &told,
            &mut self.sounds.ready,
            &mut self.sounds.before_sink,
            &mut self.sounds.before_source,
        );
        let streams = told.streams != self.streams;
        self.streams = told.streams.clone();
        self.sounds.now = told;
        if let Some(sink) = to_sink {
            self.sounds.choose(&sink, true);
        }
        if let Some(source) = to_source {
            self.sounds.choose(&source, false);
        }
        if streams {
            self.refresh()
        }
    }
}

/// Connects, then reads everything again each time something changes: two or three small answers.
fn listen(mail: &Mail<Bar>, own: &Line) -> Result<(), Box<dyn std::error::Error>> {
    use pulseaudio::protocol::{Command as C, SubscriptionMask as M};
    let place = crate::env("PULSE_SERVER").and_then(|s| s.strip_prefix("unix:").map(Into::into)).or_else(pulseaudio::socket_path_from_env).ok_or("no server")?;
    let line = UnixStream::connect(place)?;
    let mut read = BufReader::new(line.try_clone()?);
    let mut write = line.try_clone()?;
    line.set_read_timeout(Some(Duration::from_secs(5)))?;
    let cookie = pulseaudio::cookie_path_from_env().and_then(|f| std::fs::read(f).ok()).unwrap_or_default();
    p::write_command_message(&mut write, 0, &C::Auth(p::AuthParams { version: p::MAX_VERSION, supports_shm: false, supports_memfd: false, cookie }), p::MAX_VERSION)?;
    let (_, said) = p::read_reply_message::<p::AuthReply>(&mut read, p::MAX_VERSION)?;
    let version = said.version.min(p::MAX_VERSION);
    let mut props = p::Props::new();
    props.set(p::Prop::ApplicationName, c"Vanta");
    p::write_command_message(&mut write, 1, &C::SetClientName(props), version)?;
    p::read_reply_message::<p::SetClientNameReply>(&mut read, version)?;
    p::write_command_message(&mut write, 9, &C::Subscribe(M::SINK | M::SOURCE | M::SINK_INPUT | M::SERVER), version)?;
    *own.lock().unwrap() = Some((line.try_clone()?, version));
    line.set_read_timeout(None)?;
    let ask = |write: &mut UnixStream| -> Result<(), p::ProtocolError> {
        p::write_command_message(&mut *write, 2, &C::GetServerInfo, version)?;
        p::write_command_message(&mut *write, 3, &C::GetSinkInfoList, version)?;
        p::write_command_message(&mut *write, 4, &C::GetSourceInfoList, version)?;
        p::write_command_message(&mut *write, 5, &C::GetSinkInputInfoList, version)
    };
    let (mut told, mut left, mut again) = (Told::default(), 4, false);
    ask(&mut write)?;
    loop {
        let head = p::read_descriptor(&mut read)?;
        let mut body = vec![0u8; head.length as usize];
        std::io::Read::read_exact(&mut read, &mut body)?;
        if head.channel != u32::MAX || body.len() < 10 {
            continue;
        }
        // Each number comes after a letter: which kind of message, then which question it answers.
        let n = |at: usize| u32::from_be_bytes(body[at..at + 4].try_into().unwrap());
        let (kind, seq) = (n(1), n(6));
        let mut whole = Vec::with_capacity(body.len() + p::DESCRIPTOR_SIZE);
        p::write_descriptor(&mut whole, &head)?;
        whole.write_all(&body)?;
        if kind != 2 {
            // News, or a refusal: everything is read again, once for a burst.
            if kind != 0 {
                if left == 0 { left = 4; std::thread::sleep(Duration::from_millis(15)); ask(&mut write)? } else { again = true }
            } else if (2..=5).contains(&seq) {
                left = (left - 1).max(0)
            }
            continue;
        }
        let mut whole = &whole[..];
        match seq {
            2 => {
                let (_, s) = p::read_reply_message::<p::ServerInfo>(&mut whole, version)?;
                (told.sink, told.source) = (text(&s.default_sink_name), text(&s.default_source_name))
            }
            3 => {
                let (_, all) = p::read_reply_message::<Vec<p::SinkInfo>>(&mut whole, version)?;
                told.sinks = all.iter().map(|s| place_of(s.index, &s.name, &s.description, &s.props, &s.cvolume, s.muted)).collect()
            }
            4 => {
                let (_, all) = p::read_reply_message::<Vec<p::SourceInfo>>(&mut whole, version)?;
                told.sources = all.iter().filter(|s| s.monitor_of_sink_index.is_none()).map(|s| place_of(s.index, &s.name, &s.description, &s.props, &s.cvolume, s.muted)).collect()
            }
            5 => {
                let (_, all) = p::read_reply_message::<Vec<p::SinkInputInfo>>(&mut whole, version)?;
                told.streams = all.iter().map(|s| Stream { id: s.index, name: s.name.to_string_lossy().into(), app: word(&s.props, c"application.name"), binary: word(&s.props, c"application.process.binary"), pid: word(&s.props, c"application.process.id").parse().unwrap_or(0), volume: loud(&s.cvolume), muted: s.muted, channels: s.cvolume.channels().len() }).collect()
            }
            _ => continue,
        }
        left -= 1;
        if left == 0 {
            let now = told.clone();
            if !mail.send(move |b| b.sounds_told(now)) {
                return Ok(());
            }
            if std::mem::take(&mut again) {
                left = 4;
                ask(&mut write)?
            }
        }
    }
}
fn place_of(id: u32, name: &CStr, description: &Option<CString>, props: &p::Props, volume: &p::ChannelVolume, muted: bool) -> Place {
    let (long, nick) = (text(description), word(props, c"node.nick"));
    let name = name.to_string_lossy().into_owned();
    let label = if !nick.is_empty() && long.chars().count() > 34 { &nick } else if !long.is_empty() { &long } else if !nick.is_empty() { &nick } else { &name };
    let label = label.strip_prefix("Built-in Audio ").map_or(label.clone(), |l| format!("Built-in {l}"));
    Place { id, label, short: if nick.is_empty() { long } else { nick }, volume: loud(volume), muted, channels: volume.channels().len(), name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sink(id: u32, name: &str) -> Place {
        Place { id, name: name.into(), label: name.into(), short: name.into(), volume: 0.5, muted: false, channels: 2 }
    }

    #[test]
    fn bluetooth_output_switches_on_connect_and_restores_previous_on_disconnect() {
        let alsa = sink(1, "alsa_output.pci-0000_00_1f.3.analog-stereo");
        let hdmi = sink(2, "alsa_output.pci-0000_00_1f.3.hdmi-stereo");
        let jabra = sink(3, "bluez_output.11_22_33_44_55_66.1");

        let (mut ready, mut before_sink, mut before_src) = (false, String::new(), String::new());
        let t0 = Told { sinks: vec![alsa.clone(), hdmi.clone()], sink: hdmi.name.clone(), ..Told::default() };
        assert_eq!(plan_switch(&Told::default(), &t0, &mut ready, &mut before_sink, &mut before_src), (None, None));
        assert_eq!(before_sink, hdmi.name);

        // Bluetooth connects -> automatically switches to Jabra and remembers HDMI.
        let t1 = Told { sinks: vec![alsa.clone(), hdmi.clone(), jabra.clone()], sink: hdmi.name.clone(), ..Told::default() };
        assert_eq!(plan_switch(&t0, &t1, &mut ready, &mut before_sink, &mut before_src).0.as_deref(), Some(jabra.name.as_str()));
        assert_eq!(before_sink, hdmi.name);

        // Subsequent updates while connected do NOT fight manual choices.
        let t2 = Told { sinks: vec![alsa.clone(), hdmi.clone(), jabra.clone()], sink: jabra.name.clone(), ..Told::default() };
        assert_eq!(plan_switch(&t1, &t2, &mut ready, &mut before_sink, &mut before_src), (None, None));

        // Bluetooth disconnects -> automatically switches back to HDMI (what was active before).
        let t3 = Told { sinks: vec![alsa.clone(), hdmi.clone()], sink: jabra.name.clone(), ..Told::default() };
        assert_eq!(plan_switch(&t2, &t3, &mut ready, &mut before_sink, &mut before_src).0.as_deref(), Some(hdmi.name.as_str()));
    }

    #[test]
    fn startup_with_bluetooth_already_connected_falls_back_to_built_in_on_disconnect() {
        let alsa = sink(1, "alsa_output.pci-0000_00_1f.3.analog-stereo");
        let jabra = sink(2, "bluez_output.11_22_33_44_55_66.1");
        let (mut ready, mut before_sink, mut before_src) = (false, String::new(), String::new());

        let t0 = Told { sinks: vec![alsa.clone(), jabra.clone()], sink: jabra.name.clone(), ..Told::default() };
        assert_eq!(plan_switch(&Told::default(), &t0, &mut ready, &mut before_sink, &mut before_src), (None, None));
        assert_eq!(before_sink, alsa.name);

        let t1 = Told { sinks: vec![alsa.clone()], sink: alsa.name.clone(), ..Told::default() };
        assert_eq!(plan_switch(&t0, &t1, &mut ready, &mut before_sink, &mut before_src).0.as_deref(), Some(alsa.name.as_str()));
    }
}
