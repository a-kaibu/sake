//! guest/exports.c の書き方で一つの DLL だけを書いた golden (guest/exports<名前>.golden) の形の確かめ。

use std::collections::BTreeSet;

/// ゲスト `guest` の golden が、DLL の行 `dll` (`<dll> functions=0x.. names=0x..`) 一つと、その names= の数だけの重なりの無い
/// 名前の行だけを持つか。
///
/// # Errors
/// 上の形でなければ、合わない所の説明。
pub fn lists_only(guest: &str, golden: &[u8], dll: &str) -> Result<(), String> {
    let text = std::str::from_utf8(golden).map_err(|error| format!("guest/{guest}.golden が UTF-8 でない: {error}"))?;
    let (mut names, mut others) = (Vec::new(), Vec::new());
    for line in text.split("\r\n") {
        if line.starts_with(' ') {
            names.push(line);
        } else if !line.is_empty() {
            others.push(line);
        }
    }
    let (start, end) = (format!("{guest}: start"), format!("{guest}: end"));
    if others != [start.as_str(), dll, end.as_str()] {
        return Err(format!("名前でない行が {dll} だけの形でない: {others:?}"));
    }
    let declared = dll.rsplit_once("names=0x").and_then(|(_, count)| usize::from_str_radix(count, 16).ok()).ok_or_else(|| format!("names= の無い DLL の行: {dll}"))?;
    let distinct: BTreeSet<&str> = names.iter().copied().collect();
    if names.len() != declared || distinct.len() != names.len() {
        return Err(format!("名前が {} 個 (重なりを除いて {} 個) で names= の {declared} と合わない", names.len(), distinct.len()));
    }
    Ok(())
}
