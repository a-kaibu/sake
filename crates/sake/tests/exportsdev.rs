//! 後から測った hid.dll・psapi.dll の export の名前 (guest/exportsdev.golden) の形を確かめる。名前と互換層の関数の表の
//! 突き合わせは crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[cfg(test)]
#[path = "common/listing.rs"]
mod listing;

use sake_testkit::EXPORTSDEV_GOLDEN;

/// golden は二つの DLL の行だけを持ち、それぞれの names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn each_device_dll_is_listed_with_its_declared_names() -> Result<(), String> {
    let found = listing::counted(EXPORTSDEV_GOLDEN)?;
    let expected = [
        ("exportsdev: start", 0, 0),
        ("hid.dll functions=0x0000002f names=0x0000002f", 0x2f, 0x2f),
        ("psapi.dll functions=0x0000001b names=0x0000001b", 0x1b, 0x1b),
        ("exportsdev: end", 0, 0),
    ];
    if found != expected {
        return Err(format!("DLL ごとの名前の数が見出しと合わない: {found:?}"));
    }
    Ok(())
}
