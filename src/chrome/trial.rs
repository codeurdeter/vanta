//! The signed extension, then the link between Chrome and the bar as they use it. Needs openssl.
use super::bridge::{Bridge, PLACE};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

fn openssl(args: &[&str], dir: &Path, given: &[u8]) {
    let mut run = Command::new("openssl").args(args).current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("openssl");
    let _ = run.stdin.take().unwrap().write_all(given);
    assert!(run.wait().unwrap().success(), "openssl {args:?}")
}
fn varint(data: &[u8], i: &mut usize) -> usize {
    let (mut n, mut shift) = (0, 0);
    loop {
        let b = data[*i] as usize;
        *i += 1;
        n |= (b & 127) << shift;
        shift += 7;
        if b < 128 {
            return n;
        }
    }
}
fn fields(data: &[u8]) -> HashMap<usize, &[u8]> {
    let (mut found, mut i) = (HashMap::new(), 0);
    while i < data.len() {
        let tag = varint(data, &mut i);
        assert_eq!(tag & 7, 2);
        let n = varint(data, &mut i);
        found.insert(tag >> 3, &data[i..i + n]);
        i += n
    }
    found
}
fn visit(method: &str, path: &str, headers: &[(&str, &str)], body: Option<&Value>) -> (u16, Vec<u8>) {
    let mut line = TcpStream::connect(PLACE).unwrap();
    line.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let body = body.map(Value::to_string).unwrap_or_default();
    let mut text = format!("{method} {path} HTTP/1.1\r\nContent-Length: {}\r\n", body.len());
    if !headers.iter().any(|h| h.0 == "Host") {
        text += &format!("Host: {PLACE}\r\n")
    }
    headers.iter().for_each(|(k, v)| text += &format!("{k}: {v}\r\n"));
    line.write_all(format!("{text}\r\n{body}").as_bytes()).unwrap();
    let mut said = Vec::new();
    line.read_to_end(&mut said).unwrap();
    let end = said.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    (std::str::from_utf8(&said[9..12]).unwrap().parse().unwrap(), said[end + 4..].to_vec())
}

struct Folder(std::path::PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_extension_and_the_bar_talk() {
    let place = Folder(std::env::temp_dir().join(format!("vanta-bridge-{}", std::process::id())));
    let out = place.0.clone();
    std::fs::create_dir_all(&out).unwrap();
    openssl(&["genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048", "-out", "key.pem"], &out, b"");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("extension");
    std::env::set_var("VANTA_CRX_KEY_FILE", out.join("key.pem"));
    super::pack::run(&source, &out).unwrap();
    let id = std::fs::read_to_string(out.join("extension-id")).unwrap().trim().to_string();

    // Signed by the key that its ID comes from, over exactly what is inside.
    let crx = std::fs::read(out.join("ext").join(&id).join("extension.crx")).unwrap();
    assert_eq!(&crx[..8], b"Cr24\x03\0\0\0");
    let n = u32::from_le_bytes(crx[8..12].try_into().unwrap()) as usize;
    let (header, archive) = (fields(&crx[12..12 + n]), &crx[12 + n..]);
    let (proof, about) = (fields(header[&2]), header[&10000]);
    std::fs::write(out.join("public.der"), proof[&1]).unwrap();
    std::fs::write(out.join("signature"), proof[&2]).unwrap();
    openssl(&["pkey", "-pubin", "-inform", "DER", "-in", "public.der", "-out", "public.pem"], &out, b"");
    let signed = [b"CRX3 SignedData\0", &(about.len() as u32).to_le_bytes()[..], about, archive].concat();
    openssl(&["dgst", "-sha256", "-verify", "public.pem", "-signature", "signature"], &out, &signed);
    assert_eq!(id, fields(about)[&1].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect::<String>());
    let inside = |f: &str| archive.windows(f.len()).any(|w| w == f.as_bytes());
    assert!(inside("manifest.json") && inside(&std::fs::read_to_string(source.join("worker.js")).unwrap()));
    let policy: Value = serde_json::from_slice(&std::fs::read(out.join("policy.json")).unwrap()).unwrap();
    assert_eq!(policy["ExtensionSettings"][&id]["installation_mode"], "force_installed");

    let link = Bridge::new(out.clone(), out.join("settings.json"), true).unwrap();
    link.clone().start().unwrap();
    let origin = format!("chrome-extension://{id}");
    let from = |browser: &str, path: &str, data: Value| visit("POST", path, &[("Origin", &origin), ("X-Vanta-Bridge", &id), ("X-Vanta-Browser", browser)], Some(&data));
    let post = |path: &str, data: Value| -> Value {
        let (code, said) = from("", path, data);
        assert_eq!(code, 200, "{path}");
        serde_json::from_slice(&said).unwrap()
    };
    let told = |since: i64| link.next(since).1;

    assert_eq!(visit("GET", "/health", &[], None).0, 200);
    assert_eq!(visit("GET", "/health", &[("Host", "evil.example")], None).0, 403);
    assert_eq!(visit("GET", &format!("/ext/{id}/extension.crx"), &[], None).1, crx);
    assert_eq!(visit("GET", "/ext/other/extension.crx", &[], None).0, 404);
    assert_eq!(visit("POST", "/state", &[], Some(&json!([]))).0, 403);
    assert_eq!(post("/poll", json!({}))["needState"], true);
    post("/state", json!([{"id": 42, "active": true}]));
    let first = told(-1);
    assert_eq!((&first["tabs"], &first["popups"], &first["online"]), (&json!([{"id": 42, "active": true}]), &json!([]), &json!(true)));
    // A second browser does not take the place of the first one.
    assert_eq!(from("other", "/state", json!([{"id": 1}])).0, 409);
    post("/state", json!([{"id": 42}, {"id": 7, "title": "Sign in", "popup": true}]));
    let both = told(-1);
    assert_eq!((&both["tabs"][0]["id"], &both["popups"][0]["id"]), (&json!(42), &json!(7)));

    for order in [
        json!({"op": "activate_tab", "id": 42, "quick": true}), json!({"op": "go_back"}), json!({"op": "sound", "id": 7, "volume": 40}), json!({"op": "sound", "id": 7, "play": false}),
        json!({"op": "sound", "id": 7, "time": 12.5}), json!({"op": "sound", "id": 7, "step": -1}), json!({"op": "create_tab", "url": "https://a.b/?q=1", "quiet": true}), json!({"op": "move_tab", "id": 7, "index": 0}),
    ] {
        assert!(link.order(order.clone()));
        assert_eq!(post("/poll", json!({}))["commands"], json!([order]));
    }
    for wrong in [
        json!({"op": "sound", "id": 7, "volume": 400}), json!({"op": "sound", "id": 7, "mute": 1}), json!({"op": "sound", "id": 7, "play": 1}), json!({"op": "sound", "id": 7, "time": -4}),
        json!({"op": "sound", "id": 7, "time": "1"}), json!({"op": "sound", "id": 7, "step": 3}), json!({"op": "bad"}), json!({"op": "close_tab"}),
        json!({"op": "create_tab", "url": "file:///etc/passwd"}), json!({"op": "move_tab", "id": 7, "index": -1}), json!({"op": "set_bar", "width": "wide"}),
    ] {
        assert!(!link.order(wrong.clone()), "{wrong}");
    }
    let (since, all) = link.next(-1);
    assert_eq!((&all["extension"], &all["online"], &all["settings"]["compact"]), (&json!(id), &json!(true), &json!(false)));
    assert!(link.order(json!({"op": "set_bar", "width": 333})));
    assert_eq!(told(since)["settings"]["width"], 333);
    let saved: Value = serde_json::from_slice(&std::fs::read(out.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["width"], 333);
}
