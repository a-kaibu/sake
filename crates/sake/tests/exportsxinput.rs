//! 後から測った XInput の三つの版の export の名前 (guest/exportsxinput.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[path = "common/exports.rs"]
mod common;

use sake_testkit::EXPORTSXINPUT_GOLDEN;

/// golden は三つの版の DLL の行だけを持ち、それぞれの名前の行は names= の数だけ。
#[test]
fn only_xinput_is_listed_with_its_declared_names() -> Result<(), String> {
    common::listed("exportsxinput", EXPORTSXINPUT_GOLDEN, &[("xinput1_3.dll", 0x8), ("xinput1_4.dll", 0x8), ("xinput9_1_0.dll", 0x5)])
}
