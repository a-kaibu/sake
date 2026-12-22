//! 後から測った DLL の export の名前の golden (guest/exports.c の書き方) の形を確かめる。

/// ゲスト `guest` の golden が `dlls` (DLL の名前と、関数と名前の数) の行だけを順に持ち、それぞれに数だけ、重なりの無い名前の行が続くことを確かめる。
pub fn listed(guest: &str, golden: &[u8], dlls: &[(&str, usize)]) -> Result<(), String> {
    let text = std::str::from_utf8(golden).map_err(|error| format!("guest/{guest}.golden が UTF-8 でない: {error}"))?;
    let mut lines = text.split("\r\n").filter(|line| !line.is_empty()).peekable();
    if lines.next() != Some(format!("{guest}: start").as_str()) {
        return Err(format!("初めの行が {guest}: start でない"));
    }
    for (dll, declared) in dlls {
        let head = format!("{dll} functions=0x{declared:08x} names=0x{declared:08x}");
        if lines.next() != Some(head.as_str()) {
            return Err(format!("DLL の行 {head} が無い"));
        }
        let mut names = Vec::new();
        while let Some(name) = lines.next_if(|line| line.starts_with(' ')) {
            names.push(name);
        }
        let distinct: std::collections::BTreeSet<&str> = names.iter().copied().collect();
        if names.len() != *declared || distinct.len() != names.len() {
            return Err(format!("{head}: 名前が {} 個 (重なりを除いて {} 個)", names.len(), distinct.len()));
        }
    }
    if lines.collect::<Vec<_>>() != [format!("{guest}: end")] {
        return Err(format!("終わりの行が {guest}: end だけでない"));
    }
    Ok(())
}
