//! 後から DLL ごとに測った export の名前の golden (guest/exports.c の書き方) の形。

use std::collections::BTreeSet;

/// ゲスト `guest` の `golden` が、DLL `dll` の、入口が `functions` 個の行だけを持ち、`count` 個の重なりの無い名前が続くことを確かめる。
///
/// # Errors
/// UTF-8 でないか、他の行が在るか、名前の数が合わなければ、その説明。
pub fn lists_one_dll(guest: &str, golden: &[u8], dll: &str, (functions, count): (usize, usize)) -> Result<(), String> {
    let text = std::str::from_utf8(golden).map_err(|error| format!("guest/{guest}.golden が UTF-8 でない: {error}"))?;
    let (mut names, mut others) = (Vec::new(), Vec::new());
    for line in text.lines() {
        if line.starts_with(' ') { names.push(line) } else { others.push(line) }
    }
    let expected = [format!("{guest}: start"), format!("{dll} functions={functions:#010x} names={count:#010x}"), format!("{guest}: end")];
    if others != expected {
        return Err(format!("名前でない行が {dll} だけの形でない: {others:?}"));
    }
    let distinct: BTreeSet<&str> = names.iter().copied().collect();
    if names.len() != count || distinct.len() != count {
        return Err(format!("{dll} の名前が {} 個 (重なりを除いて {} 個) で names= の {count} と合わない", names.len(), distinct.len()));
    }
    Ok(())
}
