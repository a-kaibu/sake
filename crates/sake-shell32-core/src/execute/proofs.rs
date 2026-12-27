//! 名前の形とコマンド行の性質。

use super::{Command, command_line, measured_file};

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
    let line = command_line(&Command { file: &file, parameters: &parameters });
    assert_eq!(line.len(), 7);
    assert_eq!(line[0], b'"');
    assert_eq!(&line[1..3], &file);
    assert_eq!(&line[3..5], b"\" ");
    assert_eq!(&line[5..7], &parameters);
}
