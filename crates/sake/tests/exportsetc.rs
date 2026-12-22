//! 小さい DLL (rpcrt4・ncrypt・dnsapi など)の export の名前 (guest/exportsetc.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

#[path = "common/exports.rs"]
mod exports;

use sake_testkit::EXPORTSETC_GOLDEN;

/// golden は 26 個の DLL の行を頼んだ順に持ち、それぞれに names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn every_small_dll_lists_its_declared_names() -> Result<(), String> {
    exports::check("exportsetc", EXPORTSETC_GOLDEN, &["rpcrt4.dll", "ncrypt.dll", "dnsapi.dll", "dhcpcsvc.dll", "imagehlp.dll", "dbghelp.dll", "cabinet.dll", "msdmo.dll", "dxva2.dll", "shcore.dll", "powrprof.dll", "secur32.dll", "sensapi.dll", "msimg32.dll", "avrt.dll", "dwmapi.dll", "pdh.dll", "setupapi.dll", "olepro32.dll", "shfolder.dll", "wintrust.dll", "netapi32.dll", "psapi.dll", "hid.dll", "hhctrl.ocx", "bcryptprimitives.dll"])
}
