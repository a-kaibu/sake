//! 通信と暗号の DLLの export の名前 (guest/exportsnet.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[path = "common/exports.rs"]
mod exports;

use sake_testkit::EXPORTSNET_GOLDEN;

/// golden は 6 個の DLL の行を頼んだ順に持ち、それぞれに names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn every_dll_lists_its_declared_names() -> Result<(), String> {
    exports::check("exportsnet", EXPORTSNET_GOLDEN, &["ws2_32.dll", "wsock32.dll", "wininet.dll", "winhttp.dll", "crypt32.dll", "bcrypt.dll"])
}
