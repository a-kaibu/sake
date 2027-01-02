//! 写像の見え方 (MapViewOfFile の範囲) の置き方と外し方。見え方の中の VirtualAlloc・VirtualProtect・VirtualFree は [`pages`]。
//!
//! 見え方は確保の一つで、出どころ [`Origin::View`] が写像の鍵・写像の中の位置・見え方の権限を持つ。ページは
//! 写像の実体の同じ位置を見せるマッピングで、SEC_RESERVE の写像のまだ確定していないページは内容の無い予約。
//! 書くまで共有するページへ書くと kome の書き込み時の複製でそのページだけが新しい実体へ写るので、
//! 「写したページ」はマッピングの実体が写像の実体と違うページである。規則は guest/filemap.golden・
//! guest/filemap2.golden で測った。

mod image;
pub mod pages;
#[cfg(kani)]
mod proofs;
mod rules;
#[cfg(test)]
mod tests;

use kome::{BackingId, ProcessId};
use sake_geom::Span;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use self::rules::{Found, Unmap, flushable, unmap_answer};
use super::regions::{Region, Walk};
use super::space::{Allocation, Origin, Space, View, Vm, broken};
use crate::boundary::{USER_FIRST, USER_LAST};
use crate::cases::Kernel32Case;
use crate::mapping::table::{Mappings, Section, Unused};
use crate::sync::SectionKey;

/// 写像の実体の、見せる位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// 実体。
    pub backing: BackingId,
    /// 実体の中の位置。
    pub offset: u32,
}

/// 番地を含む見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// 見え方の範囲。
    pub region: Region,
    /// 見え方。
    pub view: View,
}

/// 今のプロセスの仮想メモリと、写像の表。`F` は写像の裏のファイルの道筋。
pub struct Views<'a, F> {
    /// 今のプロセスの仮想メモリ。
    pub vm: Vm<'a>,
    /// 写像の表。
    pub sections: &'a mut Mappings<F>,
    /// 今のプロセス。
    pub process: ProcessId,
    /// 他のプロセスと、その仮想メモリの覚え。
    pub others: Vec<(ProcessId, &'a Space)>,
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `addr` を含む見え方。
///
/// # 契約
/// - 拒む: 見え方の外なら `None`
/// - 後: `addr` が見え方の中ならその範囲と見え方 @test(a_view_shows_its_section_until_it_is_removed)
#[must_use]
pub fn view_at(space: &Space, addr: u32) -> Option<Placed> {
    let (base, allocation) = space.at(addr)?;
    allocation.mapped_view().map(|view| Placed { region: Region { base, len: allocation.len }, view })
}

/// `addr` を含む確保の種類と範囲 (確保の外なら長さ 0)。
fn found_at(space: &Space, addr: u32) -> (Found, Region) {
    let Some((base, allocation)) = space.at(addr) else { return (Found::Nothing, Region { base: 0, len: 0 }) };
    let found = match allocation.origin {
        Origin::Virtual => Found::Private,
        Origin::View(_) | Origin::ImageView(_) => Found::View,
        Origin::Image => Found::Image,
        Origin::Stack
        | Origin::Heap
        | Origin::CreatedHeap
        | Origin::Environment
        | Origin::ThreadTls
        | Origin::Com
        | Origin::DibBits
        | Origin::Surface
        | Origin::ScriptTables
        | Origin::GlTexts
        | Origin::SoundBuffer => Found::Other,
    };
    (found, Region { base, len: allocation.len })
}

/// `FlushViewOfFile` が範囲 `asked` を書き出せるか。見え方への書き込みは、見えたときからファイルの中身なので、書き出すものは残っていない。
///
/// # 契約
/// - 後: 先頭を含む見え方かイメージに範囲の全てが収まれば真 @test(a_view_shows_its_section_until_it_is_removed) @test(sake::guests flushview::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
#[must_use]
pub fn view_flushes(space: &Space, asked: Span<u32>) -> bool {
    let (found, region) = found_at(space, asked.start);
    flushable(found, region.len, region.offset_of(asked.start), asked.len)
}

impl<F: Eq> Views<'_, F> {
    /// 見え方の写像。
    fn section(&self, key: SectionKey) -> Result<&Section<F>, Halt> {
        self.sections.get(key).ok_or(broken("見え方の写像が無い"))
    }

    /// 見え方 `view` (写像・位置・権限) を、求めた範囲 `asked` (長さはページの倍数。先頭が 0 なら利用者の範囲の
    /// 最も低い空き) へ置いて記録する。
    ///
    /// # 契約
    /// - 前: `view.offset` と長さは写像の中 ([`crate::mapping::span`] の答え)、先頭は 64 KiB の倍数 @caller
    /// - 拒む: 写像が無い、利用者の範囲の外の先頭、置く途中の kome の失敗なら `Halt`
    /// - 後: 空きが無ければ ERROR_NOT_ENOUGH_MEMORY、求めた範囲が空いていなければ ERROR_INVALID_ADDRESS (guest/filemap.golden の placed.busy、guest/filemap2.golden の inside_reserved)。他は写像の実体の同じ位置を見せる (SEC_RESERVE のまだ確定していないページは予約だけの) マッピングを見え方の権限で置き、確保として記録し、写像の見え方を数えて先頭を返す (guest/filemap.golden の view.*・placed.free) @test(a_view_shows_its_section_until_it_is_removed) @test(a_view_that_does_not_fit_leaves_nothing) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 上の「拒む」。
    pub fn place(&mut self, view: View, asked: Region) -> Result<Result<u32, WinError>, Halt> {
        let View { section, offset, kind } = view;
        if self.section(section)?.image.is_some() {
            return self.place_image(view, asked);
        }
        let len = asked.len;
        let base = match self.start(asked)? {
            Ok(base) => base,
            Err(error) => return Ok(Err(error)),
        };
        let shown = self.sections.get(section).ok_or(broken("見え方の写像が無い"))?;
        let mut at = 0;
        while at < len {
            let run = Walk { base, offset, len, at }.run(|place| !shown.reserve || shown.committed.contains(&place));
            let region = Region { base: run.addr, len: run.len };
            let placed = if run.committed {
                self.vm.mapper.show(self.process, region, Source { backing: shown.backing, offset: run.backing }, kind.prot())?
            } else {
                self.vm.mapper.reserve(region)?
            };
            if placed.is_err() {
                if at != 0 {
                    self.vm.mapper.give_back(Region { base, len: at })?;
                }
                return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
            }
            at = run.next;
        }
        self.vm.space.allocations.insert(base, Allocation { len, protect: kind.value(), origin: Origin::View(view) });
        self.sections.view_added(section).map_err(broken)?;
        Ok(Ok(base))
    }

    /// 求めた範囲の見え方の先頭: 0 なら空きを探し、他はその範囲が空いているか。
    fn start(&mut self, asked: Region) -> Result<Result<u32, WinError>, Halt> {
        let base = asked.base;
        if base == 0 {
            return Ok(self.vm.find_user(asked.len)?.ok_or(WinError::NOT_ENOUGH_MEMORY));
        }
        let last = asked.end().ok_or(refused(Kernel32Case::AddressOutsideUserRange))?.wrapping_sub(1);
        if base < USER_FIRST || last > USER_LAST {
            return Err(refused(Kernel32Case::AddressOutsideUserRange));
        }
        let taken = self.vm.mapper.next(base)?.is_some_and(|mapping| mapping.first <= last);
        Ok(if taken { Err(WinError::INVALID_ADDRESS) } else { Ok(base) })
    }

    /// `UnmapViewOfFile`。`addr` を含む見え方を全て外す。答えは、使われなくなった写像 (実体の参照は呼んだ側が放す)。
    ///
    /// # 契約
    /// - 拒む: 見え方でも VirtualAlloc の領域でもない確保の中のアドレス、外す途中の失敗なら `Halt`
    /// - 後: 見え方の中なら (途中のアドレスでも) 見え方の全てのマッピング (写したページも) を外し、記録を消し、写像の見え方の数を減らす。ハンドルも見え方も無くなった写像は表から外す。見え方の外は ERROR_INVALID_ADDRESS (guest/filemap.golden の unmap.*) @test(a_view_shows_its_section_until_it_is_removed) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests filemap2::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 上の「拒む」。
    pub fn unmap(&mut self, addr: u32) -> Result<Result<Option<Unused>, WinError>, Halt> {
        match unmap_answer(found_at(self.vm.space, addr).0) {
            Unmap::Remove => {}
            Unmap::Refused(error) => return Ok(Err(error)),
            Unmap::Unmeasured => return Err(refused(Kernel32Case::UnmapForeignAllocation)),
        }
        let (base, allocation) = self.vm.space.at(addr).ok_or(broken("外す見え方が無い"))?;
        let (region, section) = (Region { base, len: allocation.len }, allocation.section().ok_or(broken("外す見え方の写像が無い"))?);
        self.vm.space.allocations.remove(&region.base);
        self.vm.space.marks.forget(region.pages());
        self.vm.mapper.give_back(region)?;
        self.sections.view_removed(section).map(Ok).map_err(broken)
    }
}
