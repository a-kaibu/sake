//! 後から測った XInput の三つの版の export の名前 (guest/exportsxinput.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSXINPUT_GOLDEN;

/// golden は三つの版の DLL の行だけを持ち、それぞれの名前の行は names= の数だけ。
#[test]
fn only_xinput_is_listed_with_its_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSXINPUT_GOLDEN).map_err(|error| format!("guest/exportsxinput.golden が UTF-8 でない: {error}"))?;
    let mut dlls: Vec<(&str, usize, usize)> = Vec::new();
    for line in text.split("\r\n") {
        if line.starts_with(' ') {
            dlls.last_mut().ok_or("名前が DLL の行より前にある")?.2 += 1;
        } else if let Some((dll, rest)) = line.split_once(".dll ") {
            let names = rest.split_once("names=0x").ok_or_else(|| format!("names= の無い行: {line}"))?.1;
            dlls.push((dll, usize::from_str_radix(names, 16).map_err(|error| format!("{line}: {error}"))?, 0));
        }
    }
    if dlls.iter().map(|(dll, _, _)| *dll).collect::<Vec<_>>() != ["xinput1_3", "xinput1_4", "xinput9_1_0"] {
        return Err(format!("DLL の行が XInput の三つの版だけでない: {dlls:?}"));
    }
    match dlls.iter().find(|(_, declared, found)| declared != found) {
        Some((dll, declared, found)) => Err(format!("{dll}.dll の名前が {found} 個で names= の {declared} と合わない")),
        None => Ok(()),
    }
}
