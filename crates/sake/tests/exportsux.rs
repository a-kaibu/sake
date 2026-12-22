//! 後から測った uxtheme.dll の export の名前 (guest/exportsux.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSUX_GOLDEN;

/// golden は uxtheme.dll の一つの DLL の行と、その names= の数の名前の行だけを持ち、guest/exports.golden の DLL を持たない。
#[test]
fn only_uxtheme_is_listed_with_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_one_dll("exportsux", EXPORTSUX_GOLDEN, "uxtheme.dll", (0xc7, 0x55))
}
