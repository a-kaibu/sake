//! IsOS の表 (`answer`) の、任意の種類についての性質。Windows 実機との照合は guest/shlmisc.c の縦断試験。

use sake_winapi::word::Word;

use super::{Asked, os_answer};

/// 真の種類は測った 14 個だけで、最後のエラーを変える種類は偽。サーバーと 32 ビットだけの Windows の種類は偽。
#[kani::proof]
#[kani::unwind(1)]
fn os_kinds() {
    let kind: u32 = kani::any();
    let asked = Asked { switching: kani::any(), domain: kani::any() };
    let word = if kani::any() { Word::Wide } else { Word::Narrow };
    let (holds, error) = os_answer(kind, asked, word);
    if holds {
        assert!(kind <= 0x2B && error.is_none());
    }
    // OS_WINDOWS 0・OS_SERVER 0x1D・OS_ANYSERVER 0x1D・OS_DOMAINMEMBER 0x1C は偽、OS_WOW6432 0x1E は 32 ビットだけ真、OS_NT 1 は真。
    if kind == 0 || kind == 0x1C || kind == 0x1D {
        assert!(!holds);
    }
    if kind == 0x1E {
        assert!(holds == matches!(word, Word::Narrow));
    }
    if kind == 1 {
        assert!(holds);
    }
    assert!(error.is_some() == ((kind == 0x0E && !asked.switching) || (kind == 0x1C && !asked.domain) || kind == 0x23));
}
