//! 後から測った uxtheme.dll の export の名前 (guest/exportsux.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSUX_GOLDEN;

/// golden は uxtheme.dll の一つの DLL の行と、その names= の数の名前の行だけを持ち、guest/exports.golden の DLL を持たない。
#[test]
fn only_uxtheme_is_listed_with_its_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSUX_GOLDEN).map_err(|error| format!("guest/exportsux.golden が UTF-8 でない: {error}"))?;
    let lines: Vec<&str> = text.split("\r\n").filter(|line| !line.is_empty()).collect();
    let dlls: Vec<&str> = lines.iter().copied().filter(|line| line.contains(".dll ")).collect();
    if dlls != ["uxtheme.dll functions=0x000000c7 names=0x00000055"] {
        return Err(format!("DLL の行が uxtheme.dll だけでない: {dlls:?}"));
    }
    let names = lines.iter().filter(|line| line.starts_with(' ')).count();
    if names != 0x55 {
        return Err(format!("名前が {names} 個で names= の 85 と合わない"));
    }
    Ok(())
}
