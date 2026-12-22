//! ShellExecuteExA の形の読み分け (`measured_shape`・`verb_of`・`measured_file`・`command_line`・`answer_fields`) の性質。
//! Windows 実機との照合は guest/runas.c の縦断試験。

use super::{Answer, Verb, answer_fields, command_line, measured_file, measured_shape, verb_of};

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

/// 名前は `X:\` で始まり `.exe` (大文字小文字を区別しない) で終わる 7 バイト以上だけ。
#[kani::proof]
#[kani::unwind(9)]
fn shell_execute_file() {
    let file: [u8; 8] = kani::any();
    let len: usize = kani::any_where(|&len| len <= 8);
    let text = &file[..len];
    let expected = len >= 7
        && text[0].is_ascii_alphabetic()
        && text[1] == b':'
        && text[2] == b'\\'
        && text[len - 4] == b'.'
        && text[len - 3].eq_ignore_ascii_case(&b'e')
        && text[len - 2].eq_ignore_ascii_case(&b'x')
        && text[len - 1].eq_ignore_ascii_case(&b'e');
    assert_eq!(measured_file(text), expected);
}

/// コマンド行は `"` 名前 `"` 空白 引数。
#[kani::proof]
#[kani::unwind(8)]
fn shell_execute_command() {
    let file: [u8; 2] = kani::any();
    let parameters: [u8; 2] = kani::any();
    let line = command_line(&file, &parameters);
    assert_eq!(line.len(), 7);
    assert_eq!(line[0], b'"');
    assert_eq!(&line[1..3], &file);
    assert_eq!(&line[3..5], b"\" ");
    assert_eq!(&line[5..7], &parameters);
}

/// 起こせば hInstApp 0x2A とハンドル、無ければ 2 と 0。
#[kani::proof]
#[kani::unwind(2)]
fn shell_execute_answer() {
    let handle: u32 = kani::any();
    assert_eq!(answer_fields(Answer::Started(handle)), (0x2A, handle));
    assert_eq!(answer_fields(Answer::Missing), (2, 0));
}
