//! 小さい DLL (rpcrt4・ncrypt・dnsapi など) の export の名前 (guest/exportsetc.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSETC_GOLDEN;

/// golden は 24 個の DLL の行を頼んだ順に持ち、それぞれに names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn every_small_dll_lists_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_dlls("exportsetc", EXPORTSETC_GOLDEN, &[("rpcrt4.dll", 0x23a), ("ncrypt.dll", 0xa2), ("dnsapi.dll", 0x15f), ("dhcpcsvc.dll", 0x47), ("imagehlp.dll", 0xa7), ("dbghelp.dll", 0xfa), ("cabinet.dll", 0x1a), ("dxva2.dll", 0x27), ("shcore.dll", 0x61), ("powrprof.dll", 0x8b), ("secur32.dll", 0x62), ("sensapi.dll", 0x3), ("msimg32.dll", 0x5), ("avrt.dll", 0x14), ("dwmapi.dll", 0x2c), ("pdh.dll", 0x77), ("setupapi.dll", 0x2aa), ("shfolder.dll", 0x2), ("wintrust.dll", 0xa5), ("netapi32.dll", 0x12a), ("psapi.dll", 0x1b), ("hid.dll", 0x2f), ("hhctrl.ocx", 0xa), ("bcryptprimitives.dll", 0xb)])
}
