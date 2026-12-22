//! 入れ物に入る単位の数 (`fitting`) と単位のバイトの数 (`width`) の性質。Windows 実機との照合は guest/menuwide.c の縦断試験。

use super::{Text, fitting};
use crate::run::CodePage;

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
