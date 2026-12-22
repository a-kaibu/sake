//! 通信と暗号の DLL の export の名前 (guest/exportsnet.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[path = "common/exports.rs"]
mod common;

use sake_testkit::EXPORTSNET_GOLDEN;

/// golden は六つの DLL の行を頼んだ順に持ち、それぞれに names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn every_dll_lists_its_declared_names() -> Result<(), String> {
    common::listed("exportsnet", EXPORTSNET_GOLDEN, &[("ws2_32.dll", 0xb5), ("wsock32.dll", 0x4b), ("wininet.dll", 0x12b), ("winhttp.dll", 0x5b), ("crypt32.dll", 0x136), ("bcrypt.dll", 0x3c)])
}
