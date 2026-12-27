//! ShellExecuteExA の形の読み分け (`measured_shape`・`verb_of`・`measured_file`・`command_line`) の性質。
//! Windows 実機との照合は guest/runas.c の縦断試験。

use super::{Verb, command_line, measured_file, measured_shape, verb_of};

/// 測った形は cbSize 60・fMask 0x800540・nShow 1 で、hwnd・ディレクトリ・hInstApp から hIcon が 0 のときだけ。動詞・名前・引数・hProcess は見ない。
#[kani::proof]
#[kani::unwind(2)]
fn shell_execute_shape() {
    let fields: [u32; 15] = kani::any();
    let expected = fields[0] == 60
        && fields[1] == 0x0080_0540
        && fields[2] == 0
        && fields[6] == 0
        && fields[7] == 1
        && fields[8] == 0
        && fields[9] == 0
        && fields[10] == 0
        && fields[11] == 0
        && fields[12] == 0
        && fields[13] == 0;
    assert_eq!(measured_shape(&fields), expected);
    let mut other = fields;
    other[3] = kani::any();
    other[4] = kani::any();
    other[5] = kani::any();
    other[14] = kani::any();
    assert_eq!(measured_shape(&other), measured_shape(&fields));
}

/// 動詞は NULL と、ちょうど `runas` だけを受ける。
#[kani::proof]
#[kani::unwind(7)]
fn shell_execute_verb() {
    assert_eq!(verb_of(None), Some(Verb::Default));
    let verb: [u8; 5] = kani::any();
    let len: usize = kani::any_where(|&len| len <= 5);
    let text = &verb[..len];
    assert_eq!(verb_of(Some(text)) == Some(Verb::RunAs), text == b"runas");
    assert_ne!(verb_of(Some(text)), Some(Verb::Default));
}
