//! 入れ物に入る単位の数 (`fitting`) と単位のバイトの数 (`width`) の性質。Windows 実機との照合は guest/menuwide.c の縦断試験。

use super::{Text, fitting, whole};
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::codepage::cp932::is_lead;

/// 書く単位と終わりの 0 は入れ物を超えず、入れ物に余りがあれば文字列の全てを書く。入れ物が 0 個のときだけ何も書かない。任意の長さと大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn user_text_copies() {
    let (length, capacity): (usize, Option<usize>) = (kani::any(), kani::any());
    match fitting(length, capacity) {
        None => assert_eq!(capacity, Some(0)),
        Some(written) => {
            assert!(written <= length);
            assert!(capacity.is_none_or(|room| written < room));
            assert!(written == length || capacity == Some(written + 1));
        }
    }
    assert_eq!((Text::Wide.width(), Text::Ansi(CodePage::Western).width(), Text::Ansi(CodePage::Japanese).width()), (2, 1, 1));
}

/// 切った所は文字の境で、一つより多くは戻らない: 初めから文字ごとに進んで `room` にちょうど着けば `room`、2 バイトの文字の途中なら一つ前。任意の 5 バイトと大きさ。
#[kani::proof]
#[kani::unwind(7)]
fn user_text_whole_characters() {
    let bytes: [u8; 5] = kani::any();
    let room: usize = kani::any();
    kani::assume(room <= bytes.len());
    let mut boundary = [false; 7];
    boundary[0] = true;
    let mut at = 0;
    while at < bytes.len() {
        if boundary[at] {
            boundary[at + if is_lead(bytes[at]) { 2 } else { 1 }] = true;
        }
        at += 1;
    }
    assert_eq!(whole(&bytes, room), if boundary[room] { room } else { room - 1 });
}
