//! 後から測った uxtheme.dll の export の名前 (guest/exportsux.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSUX_GOLDEN;
use sake_testkit::exports::lists_only;

/// golden は uxtheme.dll の一つの DLL の行だけを持ち、その names= の数 (85) だけ、重なりの無い名前の行が続く。
#[test]
fn only_uxtheme_is_listed_with_its_declared_names() -> Result<(), String> {
    lists_only("exportsux", EXPORTSUX_GOLDEN, "uxtheme.dll functions=0x000000c7 names=0x00000055")
}
