//! 後から測った dinput.dll・dinput8.dll の export の名前 (guest/exportsdi.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[path = "common/exports.rs"]
mod common;

use sake_testkit::EXPORTSDI_GOLDEN;

/// golden は dinput.dll と dinput8.dll の行だけを持ち、それぞれに names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn both_directinput_dlls_are_listed_with_their_declared_names() -> Result<(), String> {
    common::listed("exportsdi", EXPORTSDI_GOLDEN, &[("dinput.dll", 7), ("dinput8.dll", 6)])
}
