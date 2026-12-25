//! 見え方のページの権限の指定 (`reprotect`・`commit_protect`) の、全ての値についての性質。Windows 実機との照合は
//! guest/filemap.c・guest/filemap2.c の縦断試験。

use super::{Found, Reprotect, Unmap, commit_protect, flushable, reprotect, unmap_answer, view_free};
use crate::win::error::WinError;
use crate::win::kernel32::mapping::{SectionProtect, ViewKind};

/// 書くまで共有の見え方の写していないページは書ける権限にならず、確定も VirtualProtect も実行を足さない。
#[kani::proof]
#[kani::unwind(8)]
fn view_reprotects_follow_the_measured_table() {
    let value: u32 = kani::any();
    let copied: bool = kani::any();
    for kind in [ViewKind::NoAccess, ViewKind::Read, ViewKind::Write, ViewKind::ExecuteRead, ViewKind::ExecuteWrite, ViewKind::Copy, ViewKind::ExecuteCopy] {
        for answer in [reprotect(SectionProtect::ReadWrite, kind, copied, value), commit_protect(SectionProtect::ReadWrite, kind, value)] {
            if let Reprotect::To(prot) = answer {
                assert!(!prot.allows(kome::Access::Execute));
                assert!(!(kind == ViewKind::Copy && !copied && prot.allows(kome::Access::Write)));
            }
        }
        assert_eq!(reprotect(SectionProtect::ExecuteRead, kind, copied, value), Reprotect::Unmeasured);
    }
}

/// 見え方だけを外し、確保の外と VirtualAlloc の領域は ERROR_INVALID_ADDRESS。
#[kani::proof]
#[kani::unwind(1)]
fn unmap_answers_follow_the_measured_table() {
    let found = match kani::any::<u8>() % 4 {
        0 => Found::Nothing,
        1 => Found::Private,
        2 => Found::View,
        3 => Found::Image,
        _ => Found::Other,
    };
    let answer = unmap_answer(found);
    assert_eq!(answer == Unmap::Remove, found == Found::View);
    assert!(!matches!(answer, Unmap::Refused(error) if error != WinError::INVALID_ADDRESS));
}

/// 見え方の中の VirtualFree は、答えるなら必ず ERROR_INVALID_PARAMETER で、見え方を変えない。
#[kani::proof]
#[kani::unwind(1)]
fn view_frees_follow_the_measured_table() {
    let (release, at_base, reserve): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let answer = view_free(release, at_base, reserve);
    assert!(answer.is_none() || answer == Some(WinError::INVALID_PARAMETER));
    assert_eq!(answer.is_some(), if release { at_base } else { reserve });
}

/// どの確保・長さ・位置・大きさでも、書き出せるのは見え方とイメージの、終わりを越えない範囲だけ。
#[kani::proof]
#[kani::unwind(6)]
fn flushed_ranges() {
    let (len, into, size): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(into < len);
    let inside = u64::from(into) + u64::from(size) <= u64::from(len);
    for shown in [Found::View, Found::Image] {
        assert_eq!(flushable(shown, len, into, size), inside);
    }
    for other in [Found::Nothing, Found::Private, Found::Other] {
        assert!(!flushable(other, len, into, size));
    }
}
