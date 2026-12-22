//! 後から測った一つの DLL の export の名前の golden (guest/exports.c の書き方) の形を確かめる。

/// ゲスト `guest` の golden が `dll` の一つの DLL の行だけを持ち、その names= の数 `count` だけ、重なりの無い名前の行が続くことを確かめる。
pub fn listed(guest: &str, golden: &[u8], dll: &str, count: usize) -> Result<(), String> {
    let text = std::str::from_utf8(golden).map_err(|error| format!("guest/{guest}.golden が UTF-8 でない: {error}"))?;
    let (names, others): (Vec<&str>, Vec<&str>) = text.split("\r\n").filter(|line| !line.is_empty()).partition(|line| line.starts_with(' '));
    let expected = [format!("{guest}: start"), format!("{dll} functions=0x{count:08x} names=0x{count:08x}"), format!("{guest}: end")];
    if others != expected {
        return Err(format!("名前でない行が {dll} だけの形でない: {others:?}"));
    }
    let distinct: std::collections::BTreeSet<&str> = names.iter().copied().collect();
    if names.len() != count || distinct.len() != names.len() {
        return Err(format!("名前が {} 個 (重なりを除いて {} 個) で names= の {count} と合わない", names.len(), distinct.len()));
    }
    Ok(())
}
