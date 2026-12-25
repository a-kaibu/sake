//! 子のプロセスの純粋な規則 (`name_ends_at`・`quoted_end`・`with_extension`・`measured_arguments`) の性質。Windows 実機との照合は
//! guest/childproc.c の縦断試験。

use super::shell::{Answer, answer_fields};
use super::{measured_arguments, name_ends_at, quoted_end, reported_exit_code, with_extension};

/// 測った引数の形は七つがどれも 0 のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn child_measured_arguments() {
    let args: [u32; 7] = kani::any();
    let [a, b, c, d, e, f, g] = args;
    assert!(measured_arguments(a, b, c, d, e, f, g) == (a == 0 && b == 0 && c == 0 && d == 0 && e == 0 && f == 0 && g == 0));
}

/// 4 バイトまでのどのコマンド行と位置でも、名前の終わりは空でない語の終わりで、空白とタブの直前か終わり。先頭が語なら
/// 終わりが一つはある。
#[kani::proof]
#[kani::unwind(6)]
fn child_name_ends_at() {
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 4);
    let line = &bytes[..len];
    let end: usize = kani::any();
    let blank = |byte: u8| byte == b' ' || byte == b'\t';
    if name_ends_at(line, end) {
        assert!(end > 0 && end <= len);
        assert!(!blank(line[end - 1]));
        assert!(end == len || blank(line[end]));
    } else if end > 0 && end <= len {
        assert!(blank(line[end - 1]) || (end < len && !blank(line[end])));
    }
    if line.first().is_some_and(|&first| !blank(first)) {
        assert!((1..=len).any(|at| name_ends_at(line, at)));
    }
}

/// 4 バイトまでの引用符で始まるコマンド行で、名前の終わりは次の `"` か終わりで、中は空でなく `"` を含まない。
#[kani::proof]
#[kani::unwind(6)]
fn child_quoted_end() {
    let bytes: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len >= 1 && len <= 4 && bytes[0] == b'"');
    let line = &bytes[..len];
    match quoted_end(line) {
        Some(end) => {
            assert!(end > 1 && end <= len);
            assert!(!line[1..end].contains(&b'"'));
            assert!(end == len || line[end] == b'"');
        }
        None => assert!(len == 1 || line[1] == b'"'),
    }
}

/// 拡張子の無い最後の部分には `.exe` を足し、ある名前はそのまま。
#[kani::proof]
#[kani::unwind(8)]
fn child_with_extension() {
    let bytes: [u8; 3] = kani::any();
    let out = with_extension(&bytes);
    let last = bytes.iter().rposition(|&byte| byte == b'\\' || byte == b'/').map_or(0, |at| at + 1);
    let dotted = bytes[last..].contains(&b'.');
    assert!(out[..3] == bytes);
    if dotted {
        assert!(out.len() == 3);
    } else {
        assert!(out.len() == 7 && &out[3..] == b".exe");
    }
}

/// 終えたプロセスとスレッドはその終了コード、動いていれば STILL_ACTIVE (0x103)。任意の終了コード。
#[kani::proof]
#[kani::unwind(1)]
fn child_reported_exit_code() {
    let code: u32 = kani::any();
    assert!(reported_exit_code(Some(code)) == code);
    assert!(reported_exit_code(None) == 0x103);
}

/// 起こせば hInstApp 0x2A とハンドル、無ければ 2 と 0。
#[kani::proof]
#[kani::unwind(2)]
fn shell_execute_answer() {
    let handle: u32 = kani::any();
    assert_eq!(answer_fields(Answer::Started(handle)), (0x2A, handle));
    assert_eq!(answer_fields(Answer::Missing), (2, 0));
}
