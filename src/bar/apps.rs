//! The programs that can be opened, from their .desktop files.
use super::{find::App, guess::Name};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub fn shares() -> Vec<PathBuf> {
    let own = crate::folder("XDG_DATA_HOME", ".local/share");
    let all = crate::env("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut out = vec![own];
    out.extend(all.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    let mut seen = HashSet::new();
    out.retain(|d| seen.insert(d.clone()));
    out
}
/// The words of a command, as the desktop files write them; what stands for files is left out.
fn command(line: &str) -> Vec<String> {
    let (mut out, mut word, mut inside, mut some) = (Vec::new(), String::new(), false, false);
    let mut rest = line.chars();
    while let Some(c) = rest.next() {
        match c {
            '\\' => word.extend(rest.next()),
            '"' => (inside, some) = (!inside, true),
            ' ' | '\t' if !inside => {
                if some || !word.is_empty() { out.push(std::mem::take(&mut word)) }
                some = false
            }
            '%' => if let Some('%') = rest.next() { word.push('%') },
            c => word.push(c),
        }
    }
    if some || !word.is_empty() {
        out.push(word)
    }
    out
}
fn read(text: &str, id: String, tongues: &[String]) -> Option<App> {
    let mut own: HashMap<&str, &str> = HashMap::new();
    let lines = text.lines().map(str::trim).skip_while(|l| *l != "[Desktop Entry]").skip(1).take_while(|l| !l.starts_with('['));
    lines.filter_map(|l| l.split_once('=')).for_each(|(k, v)| { own.insert(k.trim_end(), v.trim_start()); });
    let get = |k: &str| own.get(k).copied().unwrap_or("");
    let told = |k: &str| tongues.iter().find_map(|t| own.get(&*format!("{k}[{t}]")).copied()).unwrap_or(get(k)).to_string();
    if get("Type") != "Application" || get("NoDisplay") == "true" || get("Hidden") == "true" {
        return None;
    }
    let raw = get("Exec").replace("\\\\", "\\");
    let command = command(&raw);
    // Found by the name it shows, and by the others: in English, in French, of its file and of its command. Then what it does.
    let last = |t: &str, by: char| t.rsplit(by).next().unwrap_or("").to_string();
    let mut names: Vec<Name> = [get("Name").into(), get("Name[fr]").into(), last(&id, '.'), command.first().map_or(String::new(), |c| last(c, '/'))].iter().map(|n: &String| Name::new(n)).filter(|n| !n.whole.is_empty() && !["flatpak", "sh", "bash", "env", "python3", "java"].contains(&&*n.whole)).collect();
    names.dedup();
    let about = [get("GenericName").into(), get("GenericName[fr]").into(), told("GenericName")].into_iter().chain([get("Keywords"), get("Keywords[fr]")].iter().flat_map(|k| k.split(';').map(String::from))).map(|n: String| Name::new(&n)).filter(|n| !n.whole.is_empty()).collect();
    (!command.is_empty()).then(|| App { id, name: told("Name"), generic: told("GenericName"), icon: get("Icon").into(), command, terminal: get("Terminal") == "true", class: get("StartupWMClass").into(), names, about })
}
/// The first file with a name hides those that come after it.
pub fn list() -> Vec<App> {
    let tongue = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| crate::env(k)).unwrap_or_default();
    let tongue = tongue.split(['.', '@']).next().unwrap_or("").to_string();
    let tongues = [tongue.clone(), tongue.split('_').next().unwrap_or("").to_string()];
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for share in shares() {
        let root = share.join("applications");
        let mut left = vec![root.clone()];
        while let Some(dir) = left.pop() {
            for f in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|f| f.path()) {
                if f.is_dir() {
                    left.push(f);
                    continue;
                }
                let Some(id) = f.strip_prefix(&root).ok().and_then(Path::to_str).and_then(|p| p.strip_suffix(".desktop")).map(|p| p.replace('/', "-")) else { continue };
                if seen.insert(id.clone()) {
                    out.extend(std::fs::read_to_string(&f).ok().and_then(|t| read(&t, id, &tongues)))
                }
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}
/// The program of a window, from the name the window gives itself.
pub fn lookup<'a>(all: &'a [App], name: &str) -> Option<&'a App> {
    if name.is_empty() {
        return None;
    }
    let low = name.to_lowercase();
    let last = |a: &App| a.id.rsplit('.').next().unwrap_or("").to_lowercase();
    all.iter().find(|a| a.id == name).or_else(|| all.iter().find(|a| a.id.to_lowercase() == low || a.class.to_lowercase() == low)).or_else(|| all.iter().find(|a| last(a) == low || a.name.to_lowercase() == low))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_command_loses_only_what_stands_for_files() {
        assert_eq!(command("foo --bar %U"), ["foo", "--bar"]);
        assert_eq!(command(r#"sh -c "a b \"c\"" 100%%"#), ["sh", "-c", r#"a b "c""#, "100%"]);
        let a = read("[Desktop Entry]\nType=Application\nName=Files\nName[fr]=Fichiers\nExec=pcmanfm %U\n[Desktop Action x]\nExec=no\nName=No", "pcmanfm".into(), &["fr_FR".into(), "fr".into()]).unwrap();
        assert_eq!((a.name.as_str(), a.command.len()), ("Fichiers", 1));
        assert!(["files", "fichiers", "pcmanfm"].iter().all(|n| a.names.iter().any(|m| m.whole == *n)));
        assert!(read("[Desktop Entry]\nType=Application\nNoDisplay=true\nExec=x", "x".into(), &[]).is_none())
    }
}
