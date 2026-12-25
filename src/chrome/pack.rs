//! The extension as Chrome wants it from a policy: signed (CRX3), with its update page and the policy itself.
//! VANTA_CRX_KEY_FILE names the private key, which gives the extension its ID; openssl signs with it.
use crate::env;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const FILES: [&str; 4] = ["manifest.json", "worker.js", "spare.html", "spare.js"];

fn varint(mut n: usize, out: &mut Vec<u8>) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7
    }
    out.push(n as u8)
}
fn field(number: usize, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(number << 3 | 2, &mut out);
    varint(data.len(), &mut out);
    out.extend(data);
    out
}
fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |c, b| (0..8).fold(c ^ *b as u32, |c, _| c >> 1 ^ (c & 1) * 0xEDB8_8320))
}
/// A ZIP without compression nor dates: the same files always give the same archive.
fn zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let at = out.len() as u32;
        let mut about = Vec::new();
        for v in [20u16, 0, 0, 0, 0x21] {
            about.extend(v.to_le_bytes())
        }
        for v in [crc(data), data.len() as u32, data.len() as u32] {
            about.extend(v.to_le_bytes())
        }
        about.extend((name.len() as u16).to_le_bytes());
        about.extend([0; 2]);
        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(data);
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes())
    }
    let (at, count) = (out.len() as u32, (files.len() as u16).to_le_bytes());
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count);
    out.extend(count);
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0; 2]);
    out
}
fn openssl(args: &[&str], given: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut run = Command::new("openssl").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    run.stdin.take().unwrap().write_all(given)?;
    let said = run.wait_with_output()?;
    if said.status.success() { Ok(said.stdout) } else { Err(std::io::Error::other("openssl refused")) }
}

fn build(from: &Path, to: &Path, key: &str) -> std::io::Result<String> {
    let public = openssl(&["pkey", "-in", key, "-pubout", "-outform", "DER"], b"")?;
    let raw = &Sha256::digest(&public)[..16];
    let id: String = raw.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect();
    let files = FILES.iter().map(|f| Ok((*f, std::fs::read(from.join(f))?))).collect::<std::io::Result<Vec<_>>>()?;
    let version = serde_json::from_slice::<Value>(&files[0].1)?["version"].as_str().unwrap_or_default().to_string();
    let (archive, about) = (zip(&files), field(1, raw));
    let mut signed = b"CRX3 SignedData\0".to_vec();
    signed.extend((about.len() as u32).to_le_bytes());
    signed.extend(&about);
    signed.extend(&archive);
    let proof = [field(1, &public), field(2, &openssl(&["dgst", "-sha256", "-sign", key], &signed)?)].concat();
    let header = [field(2, &proof), field(10000, &about)].concat();
    let dir = to.join("ext").join(&id);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("extension.crx"), [b"Cr24", &3u32.to_le_bytes()[..], &(header.len() as u32).to_le_bytes(), &header, &archive].concat())?;
    let place = format!("http://127.0.0.1:9999/ext/{id}");
    std::fs::write(dir.join("update.xml"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><gupdate xmlns=\"http://www.google.com/update2/response\" protocol=\"2.0\"><app appid=\"{id}\"><updatecheck codebase=\"{place}/extension.crx\" version=\"{version}\"/></app></gupdate>"))?;
    let policy = json!({"ExtensionSettings": {&id: {"installation_mode": "force_installed", "update_url": format!("{place}/update.xml"), "override_update_url": true}}});
    std::fs::write(to.join("policy.json"), format!("{policy:#}\n"))?;
    std::fs::write(to.join("extension-id"), format!("{id}\n"))?;
    Ok(id)
}

pub fn run(from: &Path, to: &Path) -> Result<String, String> {
    let key = env("VANTA_CRX_KEY_FILE").ok_or("VANTA_CRX_KEY_FILE must name a private key: openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out FILE")?;
    build(from, to, &key).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_sum_of_an_archive_is_the_usual_one() {
        assert_eq!(super::crc(b"123456789"), 0xCBF4_3926)
    }
}
