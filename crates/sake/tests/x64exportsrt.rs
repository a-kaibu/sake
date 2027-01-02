//! 後から測った x64 の opengl32.dll・bcryptprimitives.dll・userenv.dll・uxtheme.dll・bcrypt.dll・dwmapi.dll・crypt32.dll・wintrust.dll・imagehlp.dll・d2d1.dll・dwrite.dll・ncrypt.dll・psapi.dll・rpcrt4.dll・avrt.dll・sfc.dll・xinput1_3.dll・xinput1_4.dll・xinput9_1_0.dll などと windowscodecs.dll・dinput8.dll・d3dcompiler_47.dll・dinput.dll・dbghelp.dll の export の名前 (guest/x64exportsrt.golden) の形を確かめる。名前と x64 から呼べる関数の表の
//! 突き合わせは crates/sake/tests/x64exports.rs が行う。

use sake_testkit::X64EXPORTSRT_GOLDEN;

/// golden は下に並ぶ DLL の行と、その names= の数の名前の行だけを持つ。
#[test]
fn only_the_later_dlls_are_listed_with_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_dlls("x64exportsrt", X64EXPORTSRT_GOLDEN, &[("bcryptprimitives.dll", 0x0b), ("userenv.dll", 0x3b), ("uxtheme.dll", 0x55), ("bcrypt.dll", 0x3c), ("dwmapi.dll", 0x2c), ("crypt32.dll", 0x127), ("wintrust.dll", 0xa5), ("imagehlp.dll", 0xa5), ("d2d1.dll", 0x0d), ("dwrite.dll", 0x01), ("ncrypt.dll", 0xa2), ("psapi.dll", 0x1b), ("rpcrt4.dll", 0x22c), ("avrt.dll", 0x14), ("sfc.dll", 0x07), ("xinput1_3.dll", 0x08), ("xinput1_4.dll", 0x08), ("xinput9_1_0.dll", 0x05), ("hid.dll", 0x2f), ("winhttp.dll", 0x5b), ("msvfw32.dll", 0x2f), ("msdmo.dll", 0x0f), ("wininet.dll", 0x12b), ("dnsapi.dll", 0x15f), ("msimg32.dll", 0x05), ("ws2_32.dll", 0xc4), ("cabinet.dll", 0x1a), ("windowscodecs.dll", 0x75), ("dinput8.dll", 0x06), ("d3dcompiler_47.dll", 0x1d), ("dinput.dll", 0x07), ("dbghelp.dll", 0xfc), ("opengl32.dll", 0x170)])
}
