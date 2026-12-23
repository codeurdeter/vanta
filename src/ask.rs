//! One question to Claude, read on standard input; the answer comes as JSON lines. It can only answer and search the
//! web: no files, no commands, none of the settings of the user.
use crate::{env, folder, start::private};
use std::os::unix::process::CommandExt;
use std::process::Command;

const RULES: &str = "You answer inside the narrow sidebar of a Linux desktop. Be brief and direct: a few short lines, no heading, no table, no preamble. Answer in the language of the question. Search the web only when the answer depends on recent facts.";

pub fn run(what: &str, session: &str) -> Result<String, String> {
    // These conversations have a folder of their own.
    let dir = folder("XDG_STATE_HOME", ".local/state").join("vanta/ask");
    private(&dir)?;
    let mut claude = Command::new(env("VANTA_CLAUDE_BIN").unwrap_or_else(|| "claude".into()));
    claude.current_dir(dir);
    if !session.is_empty() {
        claude.args(["--resume", session]);
    }
    match what {
        "new" => claude.args(["-p", "--model", "sonnet", "--system-prompt", RULES, "--tools", "WebSearch", "--allowedTools", "WebSearch", "--strict-mcp-config", "--setting-sources", "", "--disable-slash-commands", "--output-format", "stream-json", "--include-partial-messages", "--verbose"]),
        "resume" if !session.is_empty() => &mut claude,
        _ => return Err("ask new [SESSION] | resume SESSION".into()),
    };
    Err(claude.exec().to_string())
}
