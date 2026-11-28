//! 音声の callback の側 (`Ring::pull`) は確保しない: 実時間で呼ばれるので、確保・解放・書式つきの
//! 文字列・ロック・待ちを書かない。試験 (crates/sake/tests/audio.rs) は確保の回数を数えて確かめ、
//! この規則は書いた形で確かめる。

use crate::{Repo, Report};

const AUDIO_RS: &str = "crates/sake/src/svc/audio.rs";

/// callback の側で書かないもの。
const FORBIDDEN: [&str; 14] = [
    "vec!", "Vec::", "Box::", "String", "format!", "to_vec", "to_owned", "collect", "clone()", ".push(", "Mutex", "RwLock", "sleep", "println!",
];

/// `fn pull(` の本体。
fn pull_body(text: &str) -> Option<(usize, Vec<&str>)> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|line| line.trim_start().starts_with("pub fn pull("))?;
    let indent = lines.get(start)?.len().saturating_sub(lines.get(start)?.trim_start().len());
    let close = format!("{}}}", " ".repeat(indent));
    let end = lines.iter().skip(start).position(|line| *line == close)?;
    Some((start, lines.get(start..start.saturating_add(end))?.to_vec()))
}

/// `Ring::pull` は確保しない。
pub fn pull_does_not_allocate(repo: &Repo, report: &mut Report) {
    let Some((start, body)) = pull_body(repo.text(AUDIO_RS)) else {
        report.add(AUDIO_RS, 1, "音声の callback の側 (pub fn pull) が無い");
        return;
    };
    for (offset, line) in body.iter().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        for word in FORBIDDEN.iter().filter(|word| code.contains(**word)) {
            report.add(AUDIO_RS, start.saturating_add(offset).saturating_add(1), format!("音声の callback の側で {word} を使う"));
        }
    }
}

/// 自己試験: callback の側で確保する。
pub(crate) fn allocating_pull(repo: &mut Repo) {
    repo.edit(AUDIO_RS, |text| text.replacen("        let mut missing = 0usize;", "        let mut missing = 0usize;\n        let _copy = out.to_vec();", 1));
}
