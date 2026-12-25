//! 後から測った windowscodecs.dll の export の名前 (guest/exportswic.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSWIC_GOLDEN;

/// golden は windowscodecs.dll の一つの DLL の行だけを持ち、その names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn only_windowscodecs_is_listed_with_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_dlls("exportswic", EXPORTSWIC_GOLDEN, &[("windowscodecs.dll", 0x75)])
}
