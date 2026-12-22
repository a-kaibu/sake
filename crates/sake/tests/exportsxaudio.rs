//! XAudio2 と X3DAudio と XAPOFX の DLL の export の名前 (guest/exportsxaudio.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSXAUDIO_GOLDEN;

/// golden は五つの DLL の行を頼んだ順に持ち、それぞれに names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn every_audio_dll_lists_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_dlls("exportsxaudio", EXPORTSXAUDIO_GOLDEN, &[("x3daudio1_7.dll", 0x2), ("xapofx1_5.dll", 0x1), ("xaudio2_7.dll", 0x4), ("xaudio2_8.dll", 0xb), ("xaudio2_9.dll", 0xa)])
}
