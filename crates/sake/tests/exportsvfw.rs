//! 後から測った msvfw32.dll の export の名前 (guest/exportsvfw.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[path = "common/exports.rs"]
mod common;

use sake_testkit::EXPORTSVFW_GOLDEN;

/// golden は msvfw32.dll の一つの DLL の行だけを持ち、その names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn only_msvfw32_is_listed_with_its_declared_names() -> Result<(), String> {
    common::listed("exportsvfw", EXPORTSVFW_GOLDEN, &[("msvfw32.dll", 0x2f)])
}
