//! 後から測った avrt.dll の export の名前 (guest/exportsav.golden) の形を確かめる。名前と互換層の関数の表の
//! 突き合わせは crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[cfg(test)]
#[path = "common/listing.rs"]
mod listing;

use sake_testkit::EXPORTSAV_GOLDEN;

/// golden は avrt.dll の行だけを持ち、names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn avrt_is_listed_with_its_declared_names() -> Result<(), String> {
    let found = listing::counted(EXPORTSAV_GOLDEN)?;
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
