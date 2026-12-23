//! 写像の見え方 (MapViewOfFile の範囲) の置き方・外し方と、見え方への VirtualAlloc・VirtualProtect・VirtualFree。
//!
//! 見え方は確保の一つで、出どころ [`Origin::View`] が写像の鍵・写像の中の位置・見え方の権限を持つ。ページは
//! 写像の実体の同じ位置を見せるマッピングで、SEC_RESERVE の写像のまだ確定していないページは内容の無い予約。
//! 書くまで共有するページへ書くと kome の書き込み時の複製でそのページだけが新しい実体へ写るので、
//! 「写したページ」はマッピングの実体が写像の実体と違うページである。規則は guest/filemap.golden・
//! guest/filemap2.golden で測った。

use std::collections::BTreeMap;

use kome::{BackingOffset, MapSource, Prot};

use super::{Allocation, Origin, Pages, RECORDING, USER_FIRST, USER_LAST};
use crate::end::{End, Unsupported, or_limit};
use crate::guest::{PAGE, Va};
use crate::win::cases::Kernel32Case;
use crate::win::error::WinError;
use crate::win::kernel32::mapping::{self, SectionKey, SectionProtect, ViewKind};
use crate::win::{Env, Windows, state};

/// 見え方 (確保の出どころ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    /// 写像。
    pub(in crate::win) section: SectionKey,
    /// 写像の中の、見え方の先頭の位置。
    pub(in crate::win) offset: u32,
    /// 見え方の権限。
    pub(in crate::win) kind: ViewKind,
}

/// 見え方のページへの VirtualProtect・VirtualAlloc の権限の指定の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Reprotect {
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
///
/// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
#[flux_rs::sig(fn(SectionProtect, ViewKind, bool, u32) -> Reprotect)]
pub(in crate::win) const fn reprotect(section: SectionProtect, kind: ViewKind, copied: bool, value: u32) -> Reprotect {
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
///
/// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
#[flux_rs::sig(fn(SectionProtect, ViewKind, u32) -> Reprotect)]
pub(in crate::win) const fn commit_protect(section: SectionProtect, kind: ViewKind, value: u32) -> Reprotect {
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
pub(in crate::win) enum Found {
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
pub(in crate::win) enum Unmap {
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
#[flux_rs::sig(fn(Found) -> Unmap)]
pub(in crate::win) const fn unmap_answer(found: Found) -> Unmap {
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
///
/// 篩型で絞らない: 大きさはゲストの値で、どの値でも
#[flux_rs::spec(fn(Found, u32, u32, u32) -> bool)]
pub(in crate::win) const fn flushable(found: Found, len: u32, into: u32, size: u32) -> bool {
    match (found, len.checked_sub(into)) {
        (Found::View | Found::Image, Some(rest)) => size <= rest,
        (Found::View | Found::Image, None) | (Found::Nothing | Found::Private | Found::Other, _) => false,
    }
}

/// 見え方の中の VirtualFree の答え (`release` は MEM_RELEASE、`at_base` は見え方の先頭か、`reserve` は SEC_RESERVE の写像か)。
///
/// # 契約
/// - 拒む: 先頭でない MEM_RELEASE と SEC_RESERVE でない写像の MEM_DECOMMIT は測っていない (None)
/// - 後: 見え方の先頭の MEM_RELEASE と SEC_RESERVE の写像の見え方の MEM_DECOMMIT は ERROR_INVALID_PARAMETER (guest/filemap.golden の view.virtualfree、guest/filemap2.golden の reserve.decommit) @kani(view_frees_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows)
#[flux_rs::sig(fn(bool, bool, bool) -> Option<WinError>)]
pub(in crate::win) const fn view_free(release: bool, at_base: bool, reserve: bool) -> Option<WinError> {
    match (release, at_base, reserve) {
        (true, true, _) | (false, _, true) => Some(WinError::INVALID_PARAMETER),
        (true, false, _) | (false, _, false) => None,
    }
}

/// 確保の記録 `allocations` のうち、写像 `section` の見え方の先頭・長さ・見え方。
///
/// # 契約
/// - 後: `section` の見え方を全て、先頭の順に @test(sake::guests filemap2::the_default_host_matches_windows) @test(sake::guests sharemap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&BTreeMap<u32, Allocation>, SectionKey) -> Vec<(u32, u32, View)>)]
fn views_of(allocations: &BTreeMap<u32, Allocation>, section: SectionKey) -> Vec<(u32, u32, View)> {
    let mut found = Vec::new();
    for (&at, allocation) in allocations {
        match allocation.mapped_view() {
            Some(view) if view.section == section => found.push((at, allocation.len, view)),
            Some(_) | None => {}
        }
    }
    found
}

/// 扱わない場合の名前を `api` の止まり方にする。
///
/// # 契約
/// - 後: `api` の `case` の `Unsupported`
fn unsupported(api: &'static str, case: Kernel32Case) -> End {
    End::Unsupported(Unsupported::Api { api, case: case.into() })
}

impl Windows {
    /// `addr` を含む見え方の先頭・確保・見え方。
    ///
    /// # 契約
    /// - 拒む: 見え方の外なら None
    /// - 後: `addr` が見え方の中ならその先頭・確保・見え方 @test(sake::guests filemap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> Option<(u32, Allocation, View)>)]
    pub(in crate::win) fn view_at(&self, addr: u32) -> Option<(u32, Allocation, View)> {
        let (base, allocation) = self.allocation_of(addr)?;
        allocation.mapped_view().map(|view| (base, allocation, view))
    }

    /// 見え方 `view` (写像・位置・権限) を `len` バイト (ページの倍数)、`base` (0 なら利用者の範囲の
    /// 最も低い空き) へ置いて記録する。
    ///
    /// # 契約
    /// - 前: `offset` と `len` は写像の中 ([`mapping::span`] の答え)、`base` は 64 KiB の倍数 @caller
    /// - 拒む: 写像が無い、利用者の範囲の外の先頭、置く途中の kome の失敗なら `End`
    /// - 後: 空きが無ければ ERROR_NOT_ENOUGH_MEMORY、`base` の範囲が空いていなければ ERROR_INVALID_ADDRESS (guest/filemap.golden の placed.busy、guest/filemap2.golden の inside_reserved)。他は写像の実体の同じ位置を見せる (SEC_RESERVE のまだ確定していないページは予約だけの) マッピングを見え方の権限で置き、確保として記録し、写像の見え方を数えて先頭を返す (guest/filemap.golden の view.*・placed.free) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env — 置く途中で止まる
    ///
    /// 篩型で絞らない: 番地と位置はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, &str, View, u32, u32) -> Result<Result<u32, WinError>, End>)]
    pub(in crate::win) fn map_view(&mut self, env: &mut Env<'_>, api: &'static str, view: View, len: u32, base: u32) -> Result<Result<u32, WinError>, End> {
        let View { section, offset, kind } = view;
        let base = if base == 0 {
            match self.find_user(env, len)? {
                Some(base) => base.get(),
                None => return Ok(Err(WinError::NOT_ENOUGH_MEMORY)),
            }
        } else {
            let end = base.checked_add(len).ok_or(unsupported(api, Kernel32Case::AddressOutsideUserRange))?;
            if base < USER_FIRST || end.wrapping_sub(1) > USER_LAST {
                return Err(unsupported(api, Kernel32Case::AddressOutsideUserRange));
            }
            let range = Va::new(base).range(u64::from(len)).ok_or(state("長さ 0 の見え方"))?;
            if env.kernel.next_mapping(self.core.process, range.start())?.is_some_and(|mapping| mapping.range().overlaps(range)) {
                return Ok(Err(WinError::INVALID_ADDRESS));
            }
            base
        };
        let shown = self.kernel32.mappings.get(section).ok_or(state("見え方の写像が無い"))?;
        let (backing, reserve) = (shown.backing, shown.reserve);
        let mut at = 0;
        while at < len {
            let committed = !reserve || shown.committed.contains(&offset.wrapping_add(at));
            let mut end = at.wrapping_add(PAGE);
            while end < len && (!reserve || shown.committed.contains(&offset.wrapping_add(end))) == committed {
                end = end.wrapping_add(PAGE);
            }
            let range = Va::new(base.wrapping_add(at)).range(u64::from(end.wrapping_sub(at))).ok_or(state("長さ 0 の並び"))?;
            let (source, prot) = if committed {
                (MapSource::Backing { backing, offset: BackingOffset::new(u64::from(offset.wrapping_add(at))) }, kind.prot())
            } else {
                (MapSource::Reserved, Prot::NONE)
            };
            if or_limit(env.map(&RECORDING, self.core.process, range, source, prot))?.is_err() {
                if at != 0 {
                    self.unmap(env, Va::new(base), at)?;
                }
                return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
            }
            at = end;
        }
        self.kernel32.allocations.insert(base, Allocation { len, protect: kind.value(), origin: Origin::View(view) });
        let counted = self.kernel32.mappings.get_mut(section).ok_or(state("見え方の写像が無い"))?;
        counted.views = counted.views.checked_add(1).ok_or(state("写像の見え方の数"))?;
        Ok(Ok(base))
    }

    /// `addr` を含む確保の種類・先頭・長さ (確保の外なら 0)。
    ///
    /// # 契約
    /// - 後: 確保の記録の種類と範囲 @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests flushview::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> (Found, u32, u32))]
    fn found_at(&self, addr: u32) -> (Found, u32, u32) {
        let Some((base, allocation)) = self.allocation_of(addr) else { return (Found::Nothing, 0, 0) };
        let found = match allocation.origin {
            Origin::Virtual => Found::Private,
            Origin::View(_) => Found::View,
            Origin::Image => Found::Image,
            Origin::Stack | Origin::Heap | Origin::CreatedHeap | Origin::Environment | Origin::ThreadTls | Origin::Com | Origin::DibBits | Origin::Surface | Origin::ScriptTables | Origin::GlTexts | Origin::SoundBuffer => Found::Other,
        };
        (found, base, allocation.len)
    }

    /// `FlushViewOfFile` が `addr` から `size` バイトを書き出せるか。見え方への書き込みは、見えたときからファイルの中身なので、書き出すものは残っていない。
    ///
    /// # 契約
    /// - 後: `addr` を含む確保への [`flushable`] の答え @test(sake::guests flushview::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32, u32) -> bool)]
    pub(in crate::win) fn view_flushes(&self, addr: u32, size: u32) -> bool {
        let (found, base, len) = self.found_at(addr);
        flushable(found, len, addr.wrapping_sub(base), size)
    }

    /// `UnmapViewOfFile`。`addr` を含む見え方を全て外す。
    ///
    /// # 契約
    /// - 拒む: 見え方でも VirtualAlloc の領域でもない確保の中のアドレス、外す途中の失敗なら `End`
    /// - 後: 見え方の中なら (途中のアドレスでも) 見え方の全てのマッピング (写したページも) を外し、記録を消し、写像の見え方の数を減らす。ハンドルも見え方も無くなった写像は実体の参照を放す。見え方の外は ERROR_INVALID_ADDRESS (guest/filemap.golden の unmap.*) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env, self.kernel32 — 記録を消した後で外す途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32) -> Result<Result<(), WinError>, End>)]
    pub(in crate::win) fn unmap_view(&mut self, env: &mut Env<'_>, addr: u32) -> Result<Result<(), WinError>, End> {
        let found = self.found_at(addr).0;
        match unmap_answer(found) {
            Unmap::Remove => {}
            Unmap::Refused(error) => return Ok(Err(error)),
            Unmap::Unmeasured => return Err(unsupported("UnmapViewOfFile", Kernel32Case::UnmapForeignAllocation)),
        }
        let (base, allocation, view) = self.view_at(addr).ok_or(state("外す見え方が無い"))?;
        self.kernel32.allocations.remove(&base);
        self.kernel32.page_marks.forget(Pages { first: base, end: base.saturating_add(allocation.len) });
        self.unmap(env, Va::new(base), allocation.len)?;
        if let Some(unused) = self.kernel32.mappings.view_removed(view.section)? {
            mapping::release(env, unused)?;
        }
        Ok(Ok(()))
    }

    /// 見え方の中のページ `page` のマッピングが写したページ (実体が写像の実体と違う) か。
    ///
    /// # 契約
    /// - 拒む: ページにマッピングが無いか写像が無ければ `End`
    /// - 後: マッピングが写像の実体を見せていなければ真、予約だけなら None @test(sake::guests filemap2::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, View, u32) -> Result<Option<bool>, End>)]
    fn copied_page(&self, env: &Env<'_>, view: View, page: u32) -> Result<Option<bool>, End> {
        let section = self.kernel32.mappings.get(view.section).ok_or(state("見え方の写像が無い"))?;
        let mapping = env.kernel.mapping_at(self.core.process, Va::new(page).kome())?.ok_or(state("見え方の中に穴がある"))?;
        Ok(match mapping.source() {
            MapSource::Reserved => None,
            MapSource::Backing { backing, .. } => Some(backing != section.backing),
        })
    }

    /// 見え方の中の `VirtualProtect`。成功すれば先頭のページの前の見え方。
    ///
    /// # 契約
    /// - 拒む: 大きさ 0、見え方の外にかかる範囲、予約だけのページ、ページごとに違う答え、測っていない組 ([`reprotect`]) なら `End`
    /// - 後: [`reprotect`] が INVALID_PARAMETER なら、受け取り先へ書く値 PAGE_NOACCESS とともに INVALID_PARAMETER (guest/filemap.golden の view.protect_exec、guest/filemap2.golden の copy.unwritten.protect_rw)。他は範囲の権限を変えて、先頭のページの前の見え方 @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env — 権限を変える途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, (u32, Allocation, View), u32, u32, u32) -> Result<Result<u32, (WinError, u32)>, End>)]
    pub(super) fn protect_view(&mut self, env: &mut Env<'_>, (base, Allocation { len, .. }, view): (u32, Allocation, View), addr: u32, size: u32, value: u32) -> Result<Result<u32, (WinError, u32)>, End> {
        const API: &str = "VirtualProtect";
        let pages = Pages::covering(addr, size).filter(|pages| size != 0 && pages.within(base, len)).ok_or(unsupported(API, Kernel32Case::UnmeasuredViewProtect))?;
        let section = self.kernel32.mappings.get(view.section).ok_or(state("見え方の写像が無い"))?.protect;
        let mut decided = None;
        let mut page = pages.first;
        while page < pages.end {
            let copied = self.copied_page(env, view, page)?.ok_or(unsupported(API, Kernel32Case::UnmeasuredViewProtect))?;
            let answer = reprotect(section, view.kind, copied, value);
            if decided.is_some_and(|before| before != answer) || answer == Reprotect::Unmeasured {
                return Err(unsupported(API, Kernel32Case::UnmeasuredViewProtect));
            }
            decided = Some(answer);
            page = page.wrapping_add(PAGE);
        }
        let prot = match decided {
            Some(Reprotect::To(prot)) => prot,
            Some(Reprotect::Invalid) => return Ok(Err((WinError::INVALID_PARAMETER, 1))),
            Some(Reprotect::Unmeasured) | None => return Err(unsupported(API, Kernel32Case::UnmeasuredViewProtect)),
        };
        let (Some(old), _) = self.mapping_run(env, pages.first, pages.end)? else { return Err(unsupported(API, Kernel32Case::UnmeasuredViewProtect)) };
        self.set_pages(env, pages, prot)?;
        self.kernel32.page_marks.changed(pages, prot, false);
        Ok(Ok(old))
    }

    /// 見え方の中の `VirtualAlloc(MEM_COMMIT)`。SEC_RESERVE の写像のページを確定し、確定したページはこの見え方で
    /// 求めた権限に、他の見え方 (他のプロセスのものも) ではその見え方の権限にする。
    ///
    /// # 契約
    /// - 拒む: SEC_RESERVE でない写像、大きさ 0、測っていない組 ([`commit_protect`])、書くまで共有の見え方の写したページ、置く途中の kome の失敗なら `End`
    /// - 後: 見え方の外にかかる範囲は ERROR_INVALID_ADDRESS (guest/filemap2.golden の reserve.commit_past)、[`commit_protect`] が拒めば ERROR_INVALID_PARAMETER (reserve.commit_copy_view)。他はまだ確定していないページを写像で確定して全てのプロセスの全ての見え方へ置き、範囲をこの見え方で求めた権限にして、範囲の先頭を返す (guest/filemap.golden の reserve.commit・reserve.other.*、guest/filemap2.golden の reserve.commit_*、guest/sharemap.golden の reserve.by_child・child.reserve.by_parent) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows) @test(sake::guests sharemap::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env, self.kernel32 — 確定の途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, (u32, Allocation, View), u32, u32, u32) -> Result<Result<u32, WinError>, End>)]
    pub(super) fn commit_view(&mut self, env: &mut Env<'_>, (base, Allocation { len, .. }, view): (u32, Allocation, View), addr: u32, size: u32, value: u32) -> Result<Result<u32, WinError>, End> {
        const API: &str = "VirtualAlloc";
        let shown = self.kernel32.mappings.get(view.section).ok_or(state("見え方の写像が無い"))?;
        if !shown.reserve || size == 0 {
            return Err(unsupported(API, Kernel32Case::UnmeasuredViewCommit));
        }
        let Some(pages) = Pages::covering(addr, size).filter(|pages| pages.within(base, len)) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        let prot = match commit_protect(shown.protect, view.kind, value) {
            Reprotect::To(prot) => prot,
            Reprotect::Invalid => return Ok(Err(WinError::INVALID_PARAMETER)),
            Reprotect::Unmeasured => return Err(unsupported(API, Kernel32Case::UnmeasuredViewCommit)),
        };
        let backing = shown.backing;
        let mut views = vec![(self.core.process, views_of(&self.kernel32.allocations, view.section))];
        for (&process, parked) in &self.procs.parked {
            views.push((process, views_of(&parked.kernel32.allocations, view.section)));
        }
        let placed = views.iter().fold(0usize, |sum, (_, shown)| sum.saturating_add(shown.len()));
        if u32::try_from(placed).ok() != Some(shown.views) {
            return Err(state("写像の見え方の数"));
        }
        let mut page = pages.first;
        while page < pages.end {
            let place = view.offset.wrapping_add(page.wrapping_sub(base));
            let committed = self.kernel32.mappings.get(view.section).ok_or(state("見え方の写像が無い"))?.committed.contains(&place);
            if committed {
                if self.copied_page(env, view, page)? == Some(true) {
                    return Err(unsupported(API, Kernel32Case::UnmeasuredViewCommit));
                }
            } else {
                for (process, shown) in &views {
                    for &(at, other_len, other) in shown {
                        let Some(within) = place.checked_sub(other.offset).filter(|within| *within < other_len) else { continue };
                        let range = Va::new(at.wrapping_add(within)).range(u64::from(PAGE)).ok_or(state("ページの範囲"))?;
                        env.unmap(&RECORDING, *process, range)?;
                        let source = MapSource::Backing { backing, offset: BackingOffset::new(u64::from(place)) };
                        // 外した直後の同じ範囲なので、マッピングの数は増えない。
                        or_limit(env.map(&RECORDING, *process, range, source, other.kind.prot()))?.map_err(End::Limit)?;
                    }
                }
                self.kernel32.mappings.get_mut(view.section).ok_or(state("見え方の写像が無い"))?.committed.insert(place);
            }
            page = page.wrapping_add(PAGE);
        }
        self.set_pages(env, pages, prot)?;
        Ok(Ok(pages.first))
    }

    /// `pages` の権限を `prot` にする。
    ///
    /// # 契約
    /// - 前: `pages` は見え方の中の確定したページ @caller
    /// - 拒む: kome が拒めば `End`
    /// - 後: `pages` の権限は `prot` @test(sake::guests filemap2::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — kome が権限の変更を拒む
    #[flux_rs::spec(fn(&Self, &mut Env, Pages, Prot) -> Result<(), End>)]
    fn set_pages(&self, env: &mut Env<'_>, pages: Pages, prot: Prot) -> Result<(), End> {
        let range = Va::new(pages.first).range(u64::from(pages.len())).ok_or(state("長さ 0 の並び"))?;
        or_limit(env.protect(self.core.process, range, prot))?.map_err(End::Limit).map(|_| ())
    }

    /// 見え方の中の `VirtualFree`。
    ///
    /// # 契約
    /// - 拒む: 先頭でない MEM_RELEASE、SEC_RESERVE でない写像の MEM_DECOMMIT なら `End`
    /// - 後: 見え方の先頭の MEM_RELEASE と、SEC_RESERVE の写像の見え方の MEM_DECOMMIT は何も変えずに ERROR_INVALID_PARAMETER (guest/filemap.golden の view.virtualfree、guest/filemap2.golden の reserve.decommit) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32, View, u32, bool) -> Result<WinError, End>)]
    pub(super) fn free_view(&self, base: u32, view: View, addr: u32, release: bool) -> Result<WinError, End> {
        const API: &str = "VirtualFree";
        let reserve = self.kernel32.mappings.get(view.section).ok_or(state("見え方の写像が無い"))?.reserve;
        view_free(release, addr == base, reserve).ok_or(unsupported(API, Kernel32Case::UnmeasuredViewFree))
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::*;

    /// guest/filemap.golden の view.protect_*・reserve.commit と guest/filemap2.golden の copy.*・reserve.commit_* の組。
    #[test]
    fn view_reprotects_match_the_golden() {
        let rw = SectionProtect::ReadWrite;
        assert_eq!(reprotect(rw, ViewKind::Write, false, 0x02), Reprotect::To(Prot::READ));
        assert_eq!(reprotect(rw, ViewKind::Write, false, 0x40), Reprotect::Invalid);
        assert_eq!(reprotect(rw, ViewKind::Write, false, 0x08), Reprotect::To(Prot::READ.copy_on_write()));
        assert_eq!(reprotect(rw, ViewKind::Copy, false, 0x04), Reprotect::Invalid);
        assert_eq!(reprotect(rw, ViewKind::Copy, true, 0x08), Reprotect::To(Prot::READ_WRITE));
        assert_eq!(commit_protect(rw, ViewKind::Write, 0x02), Reprotect::To(Prot::READ));
        assert_eq!(commit_protect(rw, ViewKind::Write, 0x04), Reprotect::To(Prot::READ_WRITE));
        assert_eq!(commit_protect(rw, ViewKind::Copy, 0x04), Reprotect::Invalid);
        assert_eq!(commit_protect(rw, ViewKind::Copy, 0x08), Reprotect::To(Prot::READ.copy_on_write()));
    }

    /// guest/filemap.golden の unmap.* と view.virtualfree、guest/filemap2.golden の reserve.decommit の答え。
    #[test]
    fn view_unmaps_and_frees_match_the_golden() {
        assert_eq!(unmap_answer(Found::View), Unmap::Remove);
        assert_eq!(unmap_answer(Found::Nothing), Unmap::Refused(WinError::INVALID_ADDRESS));
        assert_eq!(unmap_answer(Found::Private), Unmap::Refused(WinError::INVALID_ADDRESS));
        assert_eq!(view_free(true, true, false), Some(WinError::INVALID_PARAMETER));
        assert_eq!(view_free(false, false, true), Some(WinError::INVALID_PARAMETER));
    }
}
