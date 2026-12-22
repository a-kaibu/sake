//! 後から測った ws2_32.dll・winhttp.dll・hid.dll・psapi.dll の export の名前 (guest/exportsnet.golden) の形を確かめる。名前と互換層の関数の表の
//! 突き合わせは crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSNET_GOLDEN;

/// golden は四つの DLL の行だけを持ち、それぞれの names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn each_network_dll_is_listed_with_its_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSNET_GOLDEN).map_err(|error| format!("guest/exportsnet.golden が UTF-8 でない: {error}"))?;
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
        ("exportsnet: start", 0, 0),
        ("ws2_32.dll functions=0x000001f4 names=0x000000b5", 0xb5, 0xb5),
        ("winhttp.dll functions=0x0000005c names=0x0000005c", 0x5c, 0x5c),
        ("hid.dll functions=0x0000002f names=0x0000002f", 0x2f, 0x2f),
        ("psapi.dll functions=0x0000001b names=0x0000001b", 0x1b, 0x1b),
        ("exportsnet: end", 0, 0),
    ];
    if found != expected {
        return Err(format!("DLL ごとの名前の数が見出しと合わない: {found:?}"));
    }
    Ok(())
}
