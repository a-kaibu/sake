//! FindWindowA の題の比べ方 (`folded_title`) の性質。ウィンドウの選び方と Windows 実機との照合は guest/findwin.c の縦断試験。

use super::folded_title;
use sake_kernel32_core::codepage::CodePage;

/// 1252 の題: ASCII の 2 バイトなら ASCII の大文字にした単位で、二つの題の畳んだ形が等しいのは大文字と小文字を
/// 区別せずに等しいときだけ。ASCII でないバイトがあっても表の文字にして畳み、同じ長さの単位になる。
#[kani::proof]
#[kani::unwind(28)]
fn findwin_title_fold() {
    let left: [u8; 2] = kani::any();
    let right: [u8; 2] = kani::any();
    let folded = folded_title(&left, CodePage::Western);
    if left.is_ascii() {
        let upper = [u16::from(left[0].to_ascii_uppercase()), u16::from(left[1].to_ascii_uppercase())];
        assert!(folded.as_deref() == Some(upper.as_slice()));
        if right.is_ascii() {
            assert_eq!(folded == folded_title(&right, CodePage::Western), left.eq_ignore_ascii_case(&right));
        }
    } else {
        assert!(folded.is_some_and(|units| units.len() == 2));
    }
}

/// FindWindowExA の見始める位置: NULL は最初の子、子はその次で、自分を見直さない。
#[kani::proof]
#[kani::unwind(1)]
fn find_child_start() {
    use super::search_start;
    assert_eq!(search_start(None), Some(0));
    let at: usize = kani::any();
    match search_start(Some(at)) {
        Some(start) => assert!(start == at + 1 && start > at),
        None => assert_eq!(at, usize::MAX),
    }
}
