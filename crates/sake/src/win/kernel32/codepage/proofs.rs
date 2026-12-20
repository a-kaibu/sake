//! 1252 の表 (`western`・`western_unit`) の性質。ファイルの名前 (kernel32::path)・環境 (GetEnvironmentStringsW)・
//! FindWindowA の題がこの表で変える。Windows 実機との照合は guest/exename.c・guest/envw.c・guest/loadstr.c の縦断試験。

use super::{western, western_unit};

/// どのバイトも表の文字に読め、文字の無い 5 個 (0x81・0x8D・0x8F・0x90・0x9D) の他は同じバイトに戻る。
/// 読んだ文字は代用対にならない (名前の文字列にそのまま入る)。
#[kani::proof]
#[kani::unwind(28)]
fn codepage_western_round_trip() {
    let byte: u8 = kani::any();
    let unit = western_unit(byte);
    assert!(!(0xD800..=0xDFFF).contains(&unit));
    let hole = matches!(byte, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D);
    assert_eq!(western(unit), if hole { None } else { Some(byte) });
}
