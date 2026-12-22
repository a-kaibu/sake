//! 後から DLL ごとに測った export の名前の golden (guest/exports.c の書き方) の形。

use std::collections::BTreeSet;

/// ゲスト `guest` の golden が `dlls` (DLL の名前と、名前の数) の行だけを順に持ち、それぞれに names= の数だけ、重なりの無い名前の行が続くことを確かめる。
///
/// # Errors
/// UTF-8 でないか、他の行が在るか、名前の数が合わなければ、その説明。
pub fn lists_dlls(guest: &str, golden: &[u8], dlls: &[(&str, usize)]) -> Result<(), String> {
    let text = std::str::from_utf8(golden).map_err(|error| format!("guest/{guest}.golden が UTF-8 でない: {error}"))?;
    let (start, end) = (format!("{guest}: start\r\n"), format!("{guest}: end\r\n"));
    let body = text.strip_prefix(&start).and_then(|rest| rest.strip_suffix(&end)).ok_or("始めと終わりの行が無い")?;
    let mut lines = body.split_terminator("\r\n").peekable();
    for (dll, declared) in dlls {
        let head = lines.next().unwrap_or_default();
        if !head.starts_with(&format!("{dll} functions=0x")) || !head.ends_with(&format!(" names=0x{declared:08x}")) {
            return Err(format!("{dll} (名前 {declared} 個) の行でない: {head}"));
        }
        let mut names = Vec::new();
        while let Some(name) = lines.next_if(|line| line.starts_with(' ')) {
            names.push(name);
        }
        let distinct: BTreeSet<&str> = names.iter().copied().collect();
        if names.len() != *declared || distinct.len() != names.len() {
            return Err(format!("{dll} の名前が {} 個 (重なりを除いて {} 個) で names= の {declared} と合わない", names.len(), distinct.len()));
        }
    }
    match lines.next() {
        Some(line) => Err(format!("頼んでいない行がある: {line}")),
        None => Ok(()),
    }
}
