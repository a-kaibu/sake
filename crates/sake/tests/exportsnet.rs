//! 通信と暗号の DLL の export の名前 (guest/exportsnet.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSNET_GOLDEN;

/// golden は六つの DLL の行を頼んだ順に持ち、それぞれに names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn every_dll_lists_its_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSNET_GOLDEN).map_err(|error| format!("guest/exportsnet.golden が UTF-8 でない: {error}"))?;
    let body = text.strip_prefix("exportsnet: start\r\n").and_then(|rest| rest.strip_suffix("exportsnet: end\r\n")).ok_or("始めと終わりの行が無い")?;
    let mut dlls: Vec<(&str, usize, Vec<&str>)> = Vec::new();
    for line in body.lines() {
        if let Some(name) = line.strip_prefix(' ') {
            dlls.last_mut().ok_or("名前が DLL の行より前にある")?.2.push(name);
            continue;
        }
        let (dll, counts) = line.split_once(" functions=0x").ok_or_else(|| format!("DLL の行の形でない: {line}"))?;
        let (_, names) = counts.split_once(" names=0x").ok_or_else(|| format!("names= が無い: {line}"))?;
        dlls.push((dll, usize::from_str_radix(names, 16).map_err(|error| format!("{line}: {error}"))?, Vec::new()));
    }
    let listed: Vec<&str> = dlls.iter().map(|(dll, _, _)| *dll).collect();
    if listed != ["ws2_32.dll", "wsock32.dll", "wininet.dll", "winhttp.dll", "crypt32.dll", "bcrypt.dll"] {
        return Err(format!("DLL の並びが違う: {listed:?}"));
    }
    for (dll, declared, names) in &dlls {
        let distinct: std::collections::BTreeSet<&str> = names.iter().copied().collect();
        if names.len() != *declared || distinct.len() != names.len() {
            return Err(format!("{dll} の名前が {} 個 (重なりを除いて {} 個) で names= の {declared} と合わない", names.len(), distinct.len()));
        }
    }
    Ok(())
}
