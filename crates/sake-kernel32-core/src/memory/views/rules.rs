//! 写像の見え方への VirtualAlloc・VirtualProtect・VirtualFree・UnmapViewOfFile・FlushViewOfFile の、測った答えの表。

use kome::Prot;
use sake_winapi::error::WinError;

use crate::memory::regions::Within;
use crate::sync::{SectionProtect, ViewKind};

/// 見え方のページへの VirtualProtect・VirtualAlloc の権限の指定の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reprotect {
    /// この kome の権限にする。
    To(Prot),
    /// ERROR_INVALID_PARAMETER。
    Invalid,
    /// 測っていない組。
    Unmeasured,
}

/// READWRITE の写像の見え方 `kind` の、写したか (`copied`) どうかのページを VirtualProtect で `value` にするとき。
///
/// # 契約
/// - 後: 測った組の答え: 読み書きの見え方の写していないページは PAGE_READONLY で読むだけ、PAGE_WRITECOPY で書くまで共有、PAGE_EXECUTE_READWRITE は INVALID_PARAMETER。書くまで共有の見え方の写していないページへの PAGE_READWRITE は INVALID_PARAMETER、写したページへの PAGE_WRITECOPY は読み書きのまま (guest/filemap.golden の view.protect_*、guest/filemap2.golden の copy.*)。他は測っていない @kani(view_reprotects_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
pub(super) const fn reprotect(section: SectionProtect, kind: ViewKind, copied: bool, value: u32) -> Reprotect {
    match (section, kind, copied, value) {
        (SectionProtect::ReadWrite, ViewKind::Write, false, 0x02) => Reprotect::To(Prot::READ),
        (SectionProtect::ReadWrite, ViewKind::Write, false, 0x08) => Reprotect::To(Prot::READ.copy_on_write()),
        (SectionProtect::ReadWrite, ViewKind::Write, false, 0x40) | (SectionProtect::ReadWrite, ViewKind::Copy, false, 0x04) => Reprotect::Invalid,
        (SectionProtect::ReadWrite, ViewKind::Copy, true, 0x08) => Reprotect::To(Prot::READ_WRITE),
        _ => Reprotect::Unmeasured,
    }
}

/// SEC_RESERVE の READWRITE の写像の見え方 `kind` のページを VirtualAlloc(MEM_COMMIT) で `value` で確定するとき。
///
/// # 契約
/// - 後: 測った組の答え: 読み書きの見え方は PAGE_READONLY で読むだけ、PAGE_READWRITE で読み書き。書くまで共有の見え方は PAGE_READWRITE が INVALID_PARAMETER、PAGE_WRITECOPY で書くまで共有 (guest/filemap.golden の reserve.commit、guest/filemap2.golden の reserve.commit_*)。他は測っていない @kani(view_reprotects_follow_the_measured_table) @test(sake::guests filemap2::the_default_host_matches_windows)
pub(super) const fn commit_protect(section: SectionProtect, kind: ViewKind, value: u32) -> Reprotect {
    match (section, kind, value) {
        (SectionProtect::ReadWrite, ViewKind::Write, 0x02) => Reprotect::To(Prot::READ),
        (SectionProtect::ReadWrite, ViewKind::Write, 0x04) => Reprotect::To(Prot::READ_WRITE),
        (SectionProtect::ReadWrite, ViewKind::Copy, 0x04) => Reprotect::Invalid,
        (SectionProtect::ReadWrite, ViewKind::Copy, 0x08) => Reprotect::To(Prot::READ.copy_on_write()),
        _ => Reprotect::Unmeasured,
    }
}

/// UnmapViewOfFile が `addr` で見つけた確保の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// 確保の外。
    Nothing,
    /// VirtualAlloc の領域。
    Private,
    /// 見え方。
    View,
    /// 実行ファイルか DLL のイメージ。
    Image,
    /// 他の出どころの確保。
    Other,
}

/// UnmapViewOfFile の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unmap {
    /// 見え方を外す。
    Remove,
    /// このエラーで FALSE。
    Refused(WinError),
    /// 測っていない。
    Unmeasured,
}

/// UnmapViewOfFile が見つけた確保 `found` への答え。
///
/// # 契約
/// - 後: 見え方なら外し、確保の外と VirtualAlloc の領域は ERROR_INVALID_ADDRESS (guest/filemap.golden の unmap.again・unmap.null・unmap.private)、他は測っていない @kani(unmap_answers_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows)
pub(super) const fn unmap_answer(found: Found) -> Unmap {
    match found {
        Found::View => Unmap::Remove,
        Found::Nothing | Found::Private => Unmap::Refused(WinError::INVALID_ADDRESS),
        Found::Image | Found::Other => Unmap::Unmeasured,
    }
}

/// FlushViewOfFile が `into` の位置から `size` バイトを、見つけた確保 `found` (長さ `len`) から書き出せるか。
///
/// # 契約
/// - 後: 見え方かイメージの中で、終わりが確保の終わりを越えなければ真 (大きさ 0 も)。確保の外・他の確保・越える大きさは偽 (guest/flushview.golden) @kani(flushed_ranges) @test(sake::guests flushview::the_default_host_matches_windows)
pub(super) const fn flushable(found: Found, len: u32, into: u32, size: u32) -> bool {
    match found {
        Found::View | Found::Image => Within { len, into, size }.fits(),
        Found::Nothing | Found::Private | Found::Other => false,
    }
}

/// 見え方の中の VirtualFree の答え (`release` は MEM_RELEASE、`at_base` は見え方の先頭か、`reserve` は SEC_RESERVE の写像か)。
///
/// # 契約
/// - 拒む: 先頭でない MEM_RELEASE と SEC_RESERVE でない写像の MEM_DECOMMIT は測っていない (None)
/// - 後: 見え方の先頭の MEM_RELEASE と SEC_RESERVE の写像の見え方の MEM_DECOMMIT は ERROR_INVALID_PARAMETER (guest/filemap.golden の view.virtualfree、guest/filemap2.golden の reserve.decommit) @kani(view_frees_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows)
pub(super) const fn view_free(release: bool, at_base: bool, reserve: bool) -> Option<WinError> {
    match (release, at_base, reserve) {
        (true, true, _) | (false, _, true) => Some(WinError::INVALID_PARAMETER),
        (true, false, _) | (false, _, false) => None,
    }
}
