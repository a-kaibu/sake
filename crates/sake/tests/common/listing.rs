//! DLL の export の名前を並べた golden (guest/exports*.golden の後から測ったもの) の形を読む。

use std::collections::BTreeSet;

/// 行の並び `golden` の、見出しの行 (DLL か始めと終わり) ごとの、違う名前の数と名前の行の数。
pub fn counted(golden: &[u8]) -> Result<Vec<(&str, usize, usize)>, String> {
    let text = std::str::from_utf8(golden).map_err(|error| format!("golden が UTF-8 でない: {error}"))?;
    let mut counts: Vec<(&str, BTreeSet<&str>, usize)> = Vec::new();
    for line in text.split("\r\n").filter(|line| !line.is_empty()) {
        match (line.strip_prefix(' '), counts.last_mut()) {
            (Some(name), Some((_, names, many))) => {
                names.insert(name);
                *many = many.saturating_add(1);
            }
            (Some(name), None) => return Err(format!("DLL の行の前に名前 {name} がある")),
            (None, _) => counts.push((line, BTreeSet::new(), 0)),
        }
    }
    Ok(counts.iter().map(|(line, names, many)| (*line, names.len(), *many)).collect())
}
