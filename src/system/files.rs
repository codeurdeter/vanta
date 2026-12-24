//! Files and projects for the "Open" list, one JSON object per line. Nothing is indexed or kept.
use crate::{chrome::history::plain, env, which};
use serde_json::json;
use std::collections::{BTreeSet, VecDeque};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Hidden folders, dependencies and the network drive are left out.
fn skipped(name: &str) -> bool {
    name.starts_with('.') || ["node_modules", "__pycache__", "target", "drive"].contains(&name)
}
/// Goes through the folders, the nearest first; `each` gets a path from `home`, its name, its depth and whether it is a
/// folder, and says whether to go on.
fn walk(home: &Path, deepest: usize, mut each: impl FnMut(&Path, &str, usize, bool) -> bool) {
    let mut left = VecDeque::from([(PathBuf::new(), 1)]);
    while let Some((dir, depth)) = left.pop_front() {
        for one in std::fs::read_dir(home.join(&dir)).into_iter().flatten().flatten() {
            let (name, folder) = (one.file_name(), one.file_type().is_ok_and(|t| t.is_dir()));
            let (Some(name), path) = (name.to_str(), dir.join(&name)) else { continue };
            if !each(&path, name, depth, folder) {
                return;
            }
            if folder && depth < deepest && !skipped(name) {
                left.push_back((path, depth + 1))
            }
        }
    }
}
fn projects(home: &Path) -> Vec<PathBuf> {
    let mut found = BTreeSet::new();
    walk(home, 4, |path, name, depth, folder| {
        let above = path.parent().unwrap_or(Path::new(""));
        if name == ".git" && depth > 1 {
            found.insert(above.to_path_buf());
        } else if folder && depth == 2 && !name.starts_with('.') && (above == Path::new("projects") || above == Path::new("Projects")) {
            found.insert(path.to_path_buf());
        }
        true
    });
    found.into_iter().take(200).collect()
}
/// Every word must be in the name; the shortest names are the closest ones.
fn find(home: &Path, words: &str, longest: Duration) -> Vec<PathBuf> {
    let words: Vec<String> = words.split_whitespace().map(plain).collect();
    let (mut found, end) = (Vec::new(), Instant::now() + longest);
    if words.iter().map(|w| w.chars().count()).sum::<usize>() < 2 {
        return found;
    }
    walk(home, 7, |path, name, _, _| {
        if !skipped(name) {
            let name = plain(name);
            if words.iter().all(|w| name.contains(w.as_str())) {
                found.push(path.to_path_buf())
            }
        }
        found.len() < 400 && Instant::now() < end
    });
    found.sort_by_key(|p| p.file_name().map_or(0, |n| n.len()));
    found.truncate(8);
    found
}

pub fn run(what: &str, more: &str, kind: &str) -> Result<String, String> {
    let home = PathBuf::from(env("HOME").ok_or("No home folder.")?);
    let rows = |list: Vec<PathBuf>, project: bool| {
        let text = |p: &Path| p.to_string_lossy().into_owned();
        list.iter().map(|p| json!({"name": text(p.file_name().unwrap_or_default().as_ref()), "path": text(&home.join(p)), "place": text(p.parent().unwrap_or(Path::new(""))), "project": project}).to_string()).collect::<Vec<_>>().join("\n")
    };
    match what {
        "projects" => Ok(rows(projects(&home), true)),
        "find" => Ok(rows(find(&home, more, Duration::from_secs(2)), false)),
        "open" if Path::new(more).exists() => {
            let with = if kind == "project" && which("code").is_some() { "code" } else { "xdg-open" };
            Err(Command::new(with).arg(more).exec().to_string())
        }
        _ => Err("files projects | find WORDS | open PATH [project]".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projects_and_files_are_found() {
        let home = std::env::temp_dir().join(format!("vanta-files-{}", std::process::id()));
        for d in ["projects/one/.git", "projects/.hidden", "work/two/.git", "drive/three/.git", "a/node_modules/x"] {
            std::fs::create_dir_all(home.join(d)).unwrap()
        }
        for f in ["Été à la mer.txt", "a/mer.txt", "a/node_modules/x/mer.js", ".secret/mer.txt"] {
            let _ = std::fs::write(home.join(f), "");
        }
        assert_eq!(projects(&home), [PathBuf::from("projects/one"), "work/two".into()]);
        let look = |w| find(&home, w, Duration::from_secs(2));
        assert_eq!(look("MER"), [PathBuf::from("a/mer.txt"), "Été à la mer.txt".into()]);
        assert_eq!(look("ete mer"), [PathBuf::from("Été à la mer.txt")]);
        assert!(look("m").is_empty());
        std::fs::remove_dir_all(home).unwrap();
    }
}
