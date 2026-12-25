//! 見せる名前の範囲の性質。Windows 実機との照合は guest/filetitle.h。

use super::{BACKSLASH, COLON, DOT, Parts, hidden, title_parts};

/// 任意の 6 単位の道筋で、名前が最後の区切りの後ろの空でない部分で、区切りと `:` を含まず、除いた終わりが区切り一つか `.` で、拡張子が最後の
/// `.` から始まること。
#[kani::proof]
#[kani::unwind(8)]
fn file_title_parts() {
    let path: [u16; 6] = kani::any();
    let Ok(Parts { from, dot, end }) = title_parts(&path) else { return };
    assert!(from < end && end <= path.len() && from <= dot && dot < end);
    assert!(from == 0 || path[from - 1] == BACKSLASH);
    let i: usize = kani::any_where(|&i| from <= i && i < end);
    assert!(path[i] != BACKSLASH && path[i] != COLON);
    assert!(end == path.len() || path[end] == BACKSLASH || path[end] == DOT);
    assert!(dot == from || path[dot] == DOT);
    assert!(i <= dot || path[i] != DOT);
}

/// 任意の 4 単位の列で、見せない拡張子かが `.lnk`・`.pif`・`.scf`・`.url` のどれか (大小はどちらでも) と同じこと。
#[kani::proof]
#[kani::unwind(21)]
fn file_title_hidden() {
    let units: [u16; 4] = kani::any();
    let low = units.map(|unit| if unit >= 0x41 && unit <= 0x5A { unit + 0x20 } else { unit });
    let is = |text: &[u8; 4]| low[0] == u16::from(text[0]) && low[1] == u16::from(text[1]) && low[2] == u16::from(text[2]) && low[3] == u16::from(text[3]);
    assert_eq!(hidden(&units), is(b".lnk") || is(b".pif") || is(b".scf") || is(b".url"));
}
