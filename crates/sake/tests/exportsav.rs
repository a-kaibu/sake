//! 後から測った avrt.dll の export の名前 (guest/exportsav.golden) の形を確かめる。名前と互換層の関数の表の
//! 突き合わせは crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSAV_GOLDEN;

/// golden は avrt.dll の行だけを持ち、names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn avrt_is_listed_with_its_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSAV_GOLDEN).map_err(|error| format!("guest/exportsav.golden が UTF-8 でない: {error}"))?;
    let mut counts: Vec<(&str, std::collections::BTreeSet<&str>, usize)> = Vec::new();
    for line in text.split("\r\n").filter(|line| !line.is_empty()) {
        match (line.strip_prefix(' '), counts.last_mut()) {
            (Some(name), Some((_, names, many))) => {
                names.insert(name);
                *many += 1;
            }
            (Some(name), None) => return Err(format!("DLL の行の前に名前 {name} がある")),
            (None, _) => counts.push((line, std::collections::BTreeSet::new(), 0)),
        }
    }
    let found: Vec<(&str, usize, usize)> = counts.iter().map(|(line, names, many)| (*line, names.len(), *many)).collect();
    let expected = [
        ("exportsav: start", 0, 0),
        ("avrt.dll functions=0x00000014 names=0x00000014", 0x14, 0x14),
        ("exportsav: end", 0, 0),
    ];
    if found != expected {
        return Err(format!("DLL ごとの名前の数が見出しと合わない: {found:?}"));
    }
    Ok(())
}
