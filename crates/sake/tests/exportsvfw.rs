//! 後から測った msvfw32.dll の export の名前 (guest/exportsvfw.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSVFW_GOLDEN;

/// golden は msvfw32.dll の一つの DLL の行だけを持ち、その names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn only_msvfw32_is_listed_with_its_declared_names() -> Result<(), String> {
    let text = std::str::from_utf8(EXPORTSVFW_GOLDEN).map_err(|error| format!("guest/exportsvfw.golden が UTF-8 でない: {error}"))?;
    let (names, others): (Vec<&str>, Vec<&str>) = text.split("\r\n").filter(|line| !line.is_empty()).partition(|line| line.starts_with(' '));
    if others != ["exportsvfw: start", "msvfw32.dll functions=0x0000002f names=0x0000002f", "exportsvfw: end"] {
        return Err(format!("名前でない行が msvfw32.dll だけの形でない: {others:?}"));
    }
    let distinct: std::collections::BTreeSet<&str> = names.iter().copied().collect();
    if names.len() != 0x2f || distinct.len() != names.len() {
        return Err(format!("名前が {} 個 (重なりを除いて {} 個) で names= の 47 と合わない", names.len(), distinct.len()));
    }
    Ok(())
}
