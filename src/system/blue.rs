//! Bluetooth pairing, connection and the system agent (`org.bluez.Agent1`).
//!
//! `bluetoothctl --agent ... pair` does not register its agent in non-interactive mode on BlueZ 5.88,
//! leaves `Pairable` and `Connectable` off, and waits for its whole timeout even on immediate failure.
//! Here the bar registers its own persistent `org.bluez.Agent1` on the system bus and drives `Device1`
//! directly over D-Bus with a dedicated timeout, pausing discovery while the radio pages a device.
use super::bus::{everything, Bus, Map, Read};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{mpsc, Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};
use zbus::blocking::{connection::Builder, Connection};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

pub const BLUEZ: &str = "org.bluez";
pub const AGENT_PATH: &str = "/org/vanta/agent";

pub enum Event {
    /// Progress word shown on the device row and in the panel header.
    Step(u64, &'static str),
    /// Instruction shown under the device row (e.g. a passkey to type on a keyboard).
    Say(String, String),
    /// Incoming pairing request asking the user to click the row to confirm.
    Confirm(String, u32),
    /// The device asks for a PIN or numeric passkey typed in the bar.
    AskCode(String, bool),
    /// Any active prompt was cancelled or completed.
    Clear,
}
pub type Notify = Arc<dyn Fn(Event) + Send + Sync>;

struct Inner<T> {
    value: Option<T>,
    closed: bool,
    waker: Option<Waker>,
}
pub struct Give<T>(Option<Arc<Mutex<Inner<T>>>>);
pub struct Wait<T>(Arc<Mutex<Inner<T>>>);

pub fn oneshot<T>() -> (Give<T>, Wait<T>) {
    let inner = Arc::new(Mutex::new(Inner { value: None, closed: false, waker: None }));
    (Give(Some(inner.clone())), Wait(inner))
}
impl<T> Give<T> {
    pub fn send(mut self, v: T) {
        if let Some(inner) = self.0.take() {
            let mut s = inner.lock().unwrap();
            s.value = Some(v);
            if let Some(w) = s.waker.take() {
                w.wake()
            }
        }
    }
}
impl<T> Drop for Give<T> {
    fn drop(&mut self) {
        if let Some(inner) = self.0.take() {
            let mut s = inner.lock().unwrap();
            s.closed = true;
            if let Some(w) = s.waker.take() {
                w.wake()
            }
        }
    }
}
impl<T> Future for Wait<T> {
    type Output = Option<T>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
        let mut s = self.0.lock().unwrap();
        if let Some(v) = s.value.take() {
            Poll::Ready(Some(v))
        } else if s.closed {
            Poll::Ready(None)
        } else {
            s.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[derive(Default)]
pub struct State {
    /// Device path explicitly clicked by the user to pair or connect.
    pub target: String,
    /// Icon/kind of `target` (e.g. "audio-headset"), used for legacy "0000" PIN devices without a keypad.
    pub target_kind: String,
    /// Whether "0000" was already tried automatically for `target`.
    pub tried_zero_pin: bool,
    /// Whether the Bluetooth panel is currently open.
    pub open: bool,
    /// Known paired device paths, allowed to connect services when the panel is closed.
    pub paired: HashSet<String>,
    /// Reply channel for an active code entry or incoming confirmation.
    pub pending: Option<Give<String>>,
}
pub type Shared = Arc<Mutex<State>>;

pub fn answer(state: &Shared, text: String) {
    let pending = state.lock().unwrap().pending.take();
    if let Some(g) = pending {
        g.send(text)
    }
}
pub fn cancel_prompt(state: &Shared) {
    let _ = state.lock().unwrap().pending.take();
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
    Canceled(String),
}

pub struct Agent {
    pub state: Shared,
    pub notify: Notify,
}
impl Agent {
    fn allowed(&self, dev: &str) -> bool {
        let s = self.state.lock().unwrap();
        s.target == dev || s.open || s.paired.contains(dev)
    }
    fn ask_user(&self, dev: &str, event: Event) -> Result<Wait<String>, AgentError> {
        let mut s = self.state.lock().unwrap();
        if s.target != dev && !s.open {
            return Err(AgentError::Rejected("Not pairing".into()));
        }
        let (give, wait) = oneshot();
        s.pending = Some(give);
        drop(s);
        (self.notify)(event);
        Ok(wait)
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    fn cancel(&self) {
        cancel_prompt(&self.state);
        (self.notify)(Event::Clear);
    }

    fn authorize_service(&self, device: OwnedObjectPath, _uuid: String) -> Result<(), AgentError> {
        if self.allowed(device.as_str()) {
            Ok(())
        } else {
            Err(AgentError::Rejected("Rejected".into()))
        }
    }

    fn request_authorization(&self, device: OwnedObjectPath) -> Result<(), AgentError> {
        if self.allowed(device.as_str()) {
            Ok(())
        } else {
            Err(AgentError::Rejected("Rejected".into()))
        }
    }

    async fn request_confirmation(&self, device: OwnedObjectPath, passkey: u32) -> Result<(), AgentError> {
        let dev = device.to_string();
        let initiated = { self.state.lock().unwrap().target == dev };
        if initiated {
            (self.notify)(Event::Say(dev, format!("Code {passkey:06}")));
            return Ok(());
        }
        let wait = self.ask_user(&dev, Event::Confirm(dev.clone(), passkey))?;
        let res = wait.await;
        (self.notify)(Event::Clear);
        match res {
            Some(v) if v == "ok" => Ok(()),
            _ => Err(AgentError::Rejected("Rejected".into())),
        }
    }

    fn display_passkey(&self, device: OwnedObjectPath, passkey: u32, entered: u16) {
        let dev = device.to_string();
        if !self.allowed(&dev) {
            return;
        }
        let msg = if entered > 0 {
            format!("Type {passkey:06} on it ({entered}/6), then Enter")
        } else {
            format!("Type {passkey:06} on it, then Enter")
        };
        (self.notify)(Event::Say(dev, msg));
    }

    fn display_pin_code(&self, device: OwnedObjectPath, pincode: String) -> Result<(), AgentError> {
        let dev = device.to_string();
        if !self.allowed(&dev) {
            return Err(AgentError::Rejected("Rejected".into()));
        }
        (self.notify)(Event::Say(dev, format!("Type {pincode} on it, then Enter")));
        Ok(())
    }

    async fn request_pin_code(&self, device: OwnedObjectPath) -> Result<String, AgentError> {
        let dev = device.to_string();
        {
            let mut s = self.state.lock().unwrap();
            let auto_zero = s.target == dev
                && !s.tried_zero_pin
                && ["audio", "headset", "headphone", "mouse", "gaming", "joypad"]
                    .iter()
                    .any(|w| s.target_kind.contains(w));
            if auto_zero {
                s.tried_zero_pin = true;
                return Ok("0000".into());
            }
        }
        let wait = self.ask_user(&dev, Event::AskCode(dev.clone(), false))?;
        let res = wait.await;
        (self.notify)(Event::Clear);
        match res.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            Some(pin) => Ok(pin),
            None => Err(AgentError::Canceled("Canceled".into())),
        }
    }

    async fn request_passkey(&self, device: OwnedObjectPath) -> Result<u32, AgentError> {
        let dev = device.to_string();
        let wait = self.ask_user(&dev, Event::AskCode(dev.clone(), true))?;
        let res = wait.await;
        (self.notify)(Event::Clear);
        match res.and_then(|s| s.trim().parse::<u32>().ok()) {
            Some(code) => Ok(code),
            None => Err(AgentError::Canceled("Canceled".into())),
        }
    }
}

/// Sets a boolean D-Bus property with the required `(ssv)` variant signature.
pub fn set_bool(c: &Connection, path: &str, face: &str, name: &str, value: bool) -> zbus::Result<()> {
    let v = OwnedValue::from(value);
    c.call_method(Some(BLUEZ), path, Some("org.freedesktop.DBus.Properties"), "Set", &(face, name, v)).map(|_| ())
}

pub fn ensure_ready(c: &Connection, adapter: &str, own: &Map) {
    if !own.yes("Pairable") {
        let _ = set_bool(c, adapter, "org.bluez.Adapter1", "Pairable", true);
    }
    if !own.yes("Connectable") {
        let _ = set_bool(c, adapter, "org.bluez.Adapter1", "Connectable", true);
    }
}

/// Registers our `org.bluez.Agent1` as the default agent and makes powered adapters pairable and connectable.
pub fn register(c: &Connection, state: &Shared) {
    let Ok(agent) = OwnedObjectPath::try_from(AGENT_PATH) else { return };
    let _ = c.call_method(Some(BLUEZ), "/org/bluez", Some("org.bluez.AgentManager1"), "RegisterAgent", &(&agent, "KeyboardDisplay"));
    let _ = c.call_method(Some(BLUEZ), "/org/bluez", Some("org.bluez.AgentManager1"), "RequestDefaultAgent", &(&agent,));
    if let Ok(m) = c.call_method(Some(BLUEZ), "/", Some("org.freedesktop.DBus.ObjectManager"), "GetManagedObjects", &()) {
        if let Ok(all) = m.body().deserialize::<HashMap<OwnedObjectPath, MapOfFaces>>() {
            let mut paired = HashSet::new();
            for (p, faces) in &all {
                if let Some(own) = faces.get("org.bluez.Adapter1") {
                    if own.yes("Powered") {
                        ensure_ready(c, p.as_str(), own);
                    }
                }
                if faces.get("org.bluez.Device1").is_some_and(|d| d.yes("Paired")) {
                    paired.insert(p.to_string());
                }
            }
            state.lock().unwrap().paired = paired;
        }
    }
}
type MapOfFaces = HashMap<String, Map>;

struct TargetGuard {
    state: Shared,
    path: String,
}
impl Drop for TargetGuard {
    fn drop(&mut self) {
        let mut s = self.state.lock().unwrap();
        if s.target == self.path {
            s.target.clear();
            s.target_kind.clear();
            s.tried_zero_pin = false;
            s.pending = None;
        }
    }
}

fn error_name(e: &zbus::Error) -> &str {
    match e {
        zbus::Error::MethodError(name, _, _) => name.as_str(),
        _ => "",
    }
}

fn raw_error(e: &zbus::Error) -> String {
    match e {
        zbus::Error::MethodError(name, msg, _) => format!("{name}: {}", msg.as_deref().unwrap_or("")),
        e => e.to_string(),
    }
}

fn is_transient_radio(raw: &str) -> bool {
    ["InProgress", "busy", "Page Timeout", "page-timeout", "le-connection-abort", "ConnectionAttemptFailed", "temporarily unavailable", "profile-unavailable", "ProfileUnavailable"]
        .iter()
        .any(|w| raw.contains(w))
}

fn friendly_error(e: &zbus::Error, was_paired: bool) -> String {
    let raw = raw_error(e);
    if raw.contains("Canceled") || raw.contains("Cancelled") {
        return String::new();
    }
    if was_paired && (raw.contains("key-missing") || raw.contains("Key Missing") || raw.contains("AuthenticationFailed") || raw.contains("AuthenticationRejected")) {
        return "Refused — if in pairing mode, right-click and Forget first".into();
    }
    if raw.contains("Authentication") {
        return "Pairing refused. Keep the device in pairing mode.".into();
    }
    if raw.contains("Page Timeout") || raw.contains("page-timeout") || raw.contains("Host is down") || raw.contains("le-connection-abort") || raw.contains("ConnectionAttemptFailed") {
        return "No answer. Keep it close and in pairing mode.".into();
    }
    if raw.contains("UnknownObject") || raw.contains("DoesNotExist") {
        return "Device disappeared — put it in pairing mode again".into();
    }
    if raw.contains("ProfileUnavailable") || raw.contains("profile-unavailable") {
        return "Paired, but no audio or input profile is ready".into();
    }
    crate::reason(e)
}

fn set_trusted(bus: &Connection, path: &str, trusted: bool) {
    let _ = set_bool(bus, path, "org.bluez.Device1", "Trusted", trusted);
}

/// Stops discovery on the main `system_bus` connection (which owns the discovery session) and waits briefly so the radio settles.
fn pause_discovery(system_bus: &Bus, adapter: &str) {
    if adapter.is_empty() {
        return;
    }
    let own = adapter.to_string();
    let (tx, rx) = mpsc::channel();
    system_bus.ask(move |c| {
        let _ = c.call_method(Some(BLUEZ), &*own, Some("org.bluez.Adapter1"), "StopDiscovery", &());
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_millis(800));
    std::thread::sleep(Duration::from_millis(80));
}

fn wait_services(bus: &Connection, path: &str) {
    let deadline = Instant::now() + Duration::from_millis(2500);
    while Instant::now() < deadline {
        let Some(m) = everything(bus, BLUEZ, path, "org.bluez.Device1") else { break };
        if m.yes("ServicesResolved") || !m.yes("Connected") {
            break;
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn connect_profiles(bus: &Connection, path: &str, was_paired: bool) -> String {
    for attempt in 0..4 {
        match bus.call_method(Some(BLUEZ), path, Some("org.bluez.Device1"), "Connect", &()) {
            Ok(_) => return String::new(),
            Err(e) => {
                let name = error_name(&e);
                let raw = raw_error(&e);
                if name.ends_with(".AlreadyConnected") {
                    return String::new();
                }
                if attempt < 3 && is_transient_radio(&raw) {
                    std::thread::sleep(Duration::from_millis(500));
                    if everything(bus, BLUEZ, path, "org.bluez.Device1").is_some_and(|m| m.yes("Connected")) {
                        return String::new();
                    }
                    continue;
                }
                if everything(bus, BLUEZ, path, "org.bluez.Device1").is_some_and(|m| m.yes("Connected")) {
                    return String::new();
                }
                return friendly_error(&e, was_paired);
            }
        }
    }
    String::new()
}

pub fn cancel_device(path: String) {
    if path.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new().stack_size(128 << 10).spawn(move || {
        if let Ok(bus) = Builder::system().and_then(|b| b.method_timeout(Duration::from_secs(5)).build()) {
            let _ = bus.call_method(Some(BLUEZ), &*path, Some("org.bluez.Device1"), "CancelPairing", &());
        }
    });
}

/// Pairs, connects or disconnects one Bluetooth device on a dedicated long-timeout D-Bus connection.
/// Returns `""` on success, or one short sentence for the panel.
#[allow(clippy::too_many_arguments)]
pub fn act(adapter: &str, path: &str, kind: &str, was_paired: bool, was_connected: bool, state: &Shared, system_bus: &Bus, notify: &Notify, seq: u64) -> String {
    let bus = match Builder::system().and_then(|b| b.method_timeout(Duration::from_secs(35)).build()) {
        Ok(b) => b,
        Err(e) => return crate::reason(&e),
    };
    if was_connected {
        return match bus.call_method(Some(BLUEZ), path, Some("org.bluez.Device1"), "Disconnect", &()) {
            Ok(_) => String::new(),
            Err(e) => friendly_error(&e, true),
        };
    }

    {
        let mut s = state.lock().unwrap();
        s.target = path.to_string();
        s.target_kind = kind.to_string();
        s.tried_zero_pin = false;
        s.pending = None;
    }
    let _guard = TargetGuard { state: state.clone(), path: path.to_string() };

    if !adapter.is_empty() {
        if let Some(own) = everything(&bus, BLUEZ, adapter, "org.bluez.Adapter1") {
            ensure_ready(&bus, adapter, &own);
        }
    }

    if !was_paired {
        // NEVER call `StopDiscovery` before `Pair` on an unpaired device: BlueZ 5.88 purges every
        // unpaired `Device1` immediately when discovery stops (even with `Trusted = true`), while
        // kernel `MGMT_OP_PAIR_DEVICE` suspends radio scanning internally during `Pair` anyway.
        let mut paired_ok = false;
        let mut last_err: Option<zbus::Error> = None;
        for attempt in 0..2 {
            match bus.call_method(Some(BLUEZ), path, Some("org.bluez.Device1"), "Pair", &()) {
                Ok(_) => {
                    paired_ok = true;
                    break;
                }
                Err(e) => {
                    let name = error_name(&e);
                    let raw = raw_error(&e);
                    if name.ends_with(".AlreadyExists") {
                        paired_ok = true;
                        break;
                    }
                    if name.ends_with(".Canceled") || raw.contains("Canceled") {
                        return String::new();
                    }
                    let props = everything(&bus, BLUEZ, path, "org.bluez.Device1").unwrap_or_default();
                    if props.yes("Paired") {
                        paired_ok = true;
                        break;
                    }
                    // Peripherals without bonding support connect straight after `Trusted = true`.
                    if raw.contains("NotSupported") || raw.contains("AuthenticationNotSupported") {
                        paired_ok = true;
                        break;
                    }
                    if attempt == 0 && is_transient_radio(&raw) && !props.is_empty() {
                        last_err = Some(e);
                        std::thread::sleep(Duration::from_millis(450));
                        continue;
                    }
                    last_err = Some(e);
                    break;
                }
            }
        }
        (notify)(Event::Clear);
        if !paired_ok {
            return last_err.as_ref().map_or_else(|| "Not paired. Is it in pairing mode?".into(), |e| friendly_error(e, false));
        }
        set_trusted(&bus, path, true);
        state.lock().unwrap().paired.insert(path.to_string());
        // Now that `Paired` is true, BlueZ keeps the device permanently; stop discovery so A2DP/HID connects cleanly.
        pause_discovery(system_bus, adapter);
        (notify)(Event::Step(seq, "connecting…"));
        wait_services(&bus, path);
        return connect_profiles(&bus, path, false);
    }

    // Already paired: pause active inquiry so the radio can page the device cleanly.
    pause_discovery(system_bus, adapter);
    set_trusted(&bus, path, true);
    connect_profiles(&bus, path, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oneshot_delivers_value_and_handles_drop() {
        let (give, mut wait) = oneshot::<u32>();
        give.send(42);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        assert_eq!(Pin::new(&mut wait).poll(&mut cx), Poll::Ready(Some(42)));

        let (give2, mut wait2) = oneshot::<u32>();
        drop(give2);
        assert_eq!(Pin::new(&mut wait2).poll(&mut cx), Poll::Ready(None));
    }

    #[test]
    fn friendly_errors_explain_common_bluez_failures() {
        let key_err = zbus::Error::Failure("org.bluez.Error.Failed: br-connection-key-missing".into());
        assert!(friendly_error(&key_err, true).contains("Forget"));

        let timeout_err = zbus::Error::Failure("org.bluez.Error.Failed: Page Timeout".into());
        assert!(friendly_error(&timeout_err, false).contains("pairing mode"));

        let cancel_err = zbus::Error::Failure("org.bluez.Error.Canceled: Canceled".into());
        assert_eq!(friendly_error(&cancel_err, false), "");
    }

    #[test]
    fn agent_answers_bluez_callbacks_over_dbus() {
        let Ok(server) = Builder::session().and_then(|b| {
            let state = Shared::default();
            state.lock().unwrap().target = "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF".into();
            let s2 = state.clone();
            let notify: Notify = Arc::new(move |ev| {
                if let Event::AskCode(_, true) = ev {
                    let st = s2.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(20));
                        answer(&st, "048291".into());
                    });
                }
            });
            b.serve_at(AGENT_PATH, Agent { state, notify })?.build()
        }) else {
            return;
        };
        let me = server.unique_name().unwrap().to_string();
        let client = Connection::session().unwrap();
        let dev = OwnedObjectPath::try_from("/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF").unwrap();
        let stranger = OwnedObjectPath::try_from("/org/bluez/hci0/dev_00_11_22_33_44_55").unwrap();

        // User-initiated target is auto-confirmed and authorized.
        assert!(client.call_method(Some(&*me), AGENT_PATH, Some("org.bluez.Agent1"), "RequestConfirmation", &(&dev, 123456u32)).is_ok());
        assert!(client.call_method(Some(&*me), AGENT_PATH, Some("org.bluez.Agent1"), "AuthorizeService", &(&dev, "0000110b-0000-1000-8000-00805f9b34fb")).is_ok());

        // Async passkey entry resolves over D-Bus without blocking the object server.
        let reply = client.call_method(Some(&*me), AGENT_PATH, Some("org.bluez.Agent1"), "RequestPasskey", &(&dev,)).unwrap();
        assert_eq!(reply.body().deserialize::<u32>().unwrap(), 48291);

        // Unsolicited stranger while panel is closed is rejected with org.bluez.Error.Rejected.
        let err = client.call_method(Some(&*me), AGENT_PATH, Some("org.bluez.Agent1"), "RequestAuthorization", &(&stranger,)).unwrap_err();
        assert_eq!(error_name(&err), "org.bluez.Error.Rejected");
    }

    #[test]
    fn headset_pin_falls_back_to_0000_first_and_set_bool_uses_variant() {
        let state = Shared::default();
        {
            let mut s = state.lock().unwrap();
            s.target = "/org/bluez/hci0/dev_11_22_33_44_55_66".into();
            s.target_kind = "audio-headset".into();
        }
        let Ok(server) = Builder::session().and_then(|b| {
            let st = state.clone();
            let notify: Notify = Arc::new(|_| {});
            b.serve_at(AGENT_PATH, Agent { state: st, notify })?.build()
        }) else {
            return;
        };
        let me = server.unique_name().unwrap().to_string();
        let client = Connection::session().unwrap();
        let dev = OwnedObjectPath::try_from("/org/bluez/hci0/dev_11_22_33_44_55_66").unwrap();
        let pin: String = client.call_method(Some(&*me), AGENT_PATH, Some("org.bluez.Agent1"), "RequestPinCode", &(&dev,)).unwrap().body().deserialize().unwrap();
        assert_eq!(pin, "0000");

        if let Ok(sys) = Connection::system() {
            assert!(set_bool(&sys, "/org/bluez/hci0", "org.bluez.Adapter1", "Connectable", true).is_ok());
        }
    }
}
