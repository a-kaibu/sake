//! 後から測った uxtheme.dll の export の名前 (guest/exportsux.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[path = "common/exports.rs"]
mod common;

use sake_testkit::EXPORTSUX_GOLDEN;

/// golden は uxtheme.dll の一つの DLL の行と、その names= の数の名前の行だけを持ち、guest/exports.golden の DLL を持たない。
#[test]
fn only_uxtheme_is_listed_with_its_declared_names() -> Result<(), String> {
    common::listed("exportsux", EXPORTSUX_GOLDEN, &[("uxtheme.dll", 0x55)])
}
