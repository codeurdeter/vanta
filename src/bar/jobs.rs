//! Programs started by the bar, and the few files it writes. Nothing here waits in the bar itself.
use super::core::Mail;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// What the bar alone may know, and its place on the processor, are not given to the programs it opens.
fn plain(command: &mut Command) -> &mut Command {
    command.env_remove("VANTA_UI_TOKEN").env_remove("VANTA_NICE")
}
fn command(args: &[&str]) -> Command {
    let mut c = Command::new(args[0]);
    c.args(&args[1..]);
    plain(&mut c);
    c
}
pub fn me() -> String {
    std::env::current_exe().map_or("vanta".into(), |p| p.to_string_lossy().trim_end_matches(" (deleted)").to_string())
}
pub fn chrome() -> String {
    crate::env("VANTA_CHROME_BIN").unwrap_or_else(|| "google-chrome-stable".into())
}
/// A program that lives without the bar.
pub fn detached(args: &[&str]) {
    if args.is_empty() {
        return;
    }
    let mut c = command(args);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    let name = args[0].to_string();
    // (someone has to hear that it has ended, or it would stay in the list of the system)
    let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || match c.spawn() {
        Ok(mut child) => drop(child.wait()),
        Err(e) => eprintln!("{name}: {e}"),
    });
}
/// What a program says, once it has ended.
pub fn said(args: &[&str]) -> String {
    command(args).stdin(Stdio::null()).stderr(Stdio::null()).output().map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned())
}
/// A program that is followed until it ends.
pub fn follow<B: 'static>(mail: &Mail<B>, args: &[&str], done: impl FnOnce(&mut B) + Send + 'static) -> Option<u32> {
    let mut child = command(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| eprintln!("{}: {e}", args[0])).ok()?;
    let id = child.id();
    mail.job(move || child.wait().is_ok(), |b, _| done(b));
    Some(id)
}
pub fn interrupt(pid: u32) {
    if let Some(p) = rustix::process::Pid::from_raw(pid as i32) {
        let _ = rustix::process::kill_process(p, rustix::process::Signal::INT);
    }
}
/// A program that is given a text, and heard line by line until it ends.
pub fn talk<B: 'static>(mail: &Mail<B>, args: Vec<String>, text: String, line: impl Fn(&mut B, String) + Send + Sync + Clone + 'static, done: impl FnOnce(&mut B) + Send + 'static) {
    let to = mail.clone();
    mail.job(move || {
        let all: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut c = command(&all);
        // It ends with the bar.
        unsafe { c.pre_exec(|| rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::TERM)).map_err(Into::into)); }
        let Ok(mut child) = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return };
        if let Some(mut i) = child.stdin.take() {
            let _ = i.write_all(text.as_bytes());
        }
        for l in child.stdout.take().into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
            let line = line.clone();
            if !to.send(move |b| line(b, l)) {
                break;
            }
        }
        let _ = child.wait();
    }, |b, _| done(b))
}
/// Written beside, then put in its place: a stop in the middle never leaves half a file.
pub fn replace(path: &Path, data: &[u8]) {
    let mut beside = path.as_os_str().to_owned();
    beside.push(".new");
    let write = || -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&beside)?.write_all(data)?;
        std::fs::rename(&beside, path)
    };
    if let Err(e) = write() {
        eprintln!("{}: {e}", path.display())
    }
}

/// One page of the network, by the library of the system: the bar carries no code of its own for secure connections.
pub fn fetch(url: &str) -> Option<String> {
    use std::ffi::{c_char, c_int, c_long, c_void, CString};
    use std::sync::OnceLock;
    type Init = unsafe extern "C" fn() -> *mut c_void;
    type Set = unsafe extern "C" fn(*mut c_void, c_int, ...) -> c_int;
    type One = unsafe extern "C" fn(*mut c_void) -> c_int;
    type Info = unsafe extern "C" fn(*mut c_void, c_int, ...) -> c_int;
    struct Curl {
        _lib: libloading::Library,
        init: Init,
        set: Set,
        perform: One,
        info: Info,
    }
    /// A line that stays open between two words typed.
    struct Line(*mut c_void);
    unsafe impl Send for Line {}
    static CURL: OnceLock<Option<Curl>> = OnceLock::new();
    static LINE: std::sync::Mutex<Option<Line>> = std::sync::Mutex::new(None);
    unsafe extern "C" fn take(data: *const u8, size: usize, n: usize, to: *mut c_void) -> usize {
        let (to, len) = (unsafe { &mut *(to as *mut Vec<u8>) }, size * n);
        if to.len() + len > 1 << 20 {
            return 0;
        }
        to.extend_from_slice(unsafe { std::slice::from_raw_parts(data, len) });
        len
    }
    let curl = CURL.get_or_init(|| unsafe {
        let lib = libloading::Library::new("libcurl.so.4").ok()?;
        let (init, set, perform, info) = (*lib.get::<Init>(b"curl_easy_init\0").ok()?, *lib.get::<Set>(b"curl_easy_setopt\0").ok()?, *lib.get::<One>(b"curl_easy_perform\0").ok()?, *lib.get::<Info>(b"curl_easy_getinfo\0").ok()?);
        lib.get::<unsafe extern "C" fn(c_long) -> c_int>(b"curl_global_init\0").ok()?(3);
        Some(Curl { _lib: lib, init, set, perform, info })
    }).as_ref()?;
    let url = CString::new(url).ok()?;
    let mut line = LINE.lock().unwrap();
    let mut out: Vec<u8> = Vec::new();
    let mut code: c_long = 0;
    unsafe {
        if line.is_none() {
            let h = (curl.init)();
            if h.is_null() {
                return None;
            }
            *line = Some(Line(h))
        }
        let h = line.as_ref()?.0;
        // URL, function and place for the answer, no signals, 5 seconds, web addresses only.
        (curl.set)(h, 10002, url.as_ptr());
        (curl.set)(h, 20011, take as unsafe extern "C" fn(*const u8, usize, usize, *mut c_void) -> usize);
        (curl.set)(h, 10001, &mut out as *mut Vec<u8> as *mut c_void);
        (curl.set)(h, 99, 1 as c_long);
        (curl.set)(h, 13, 5 as c_long);
        (curl.set)(h, 10318, c"http,https".as_ptr() as *const c_char);
        if (curl.perform)(h) != 0 {
            return None;
        }
        (curl.info)(h, 0x200002, &mut code as *mut c_long);
    }
    (code == 200).then(|| String::from_utf8(out).unwrap_or_else(|e| e.into_bytes().iter().map(|b| *b as char).collect()))
}
