//! 番地の対応を外しても残る内容の保持と、番地の対応の移し替え。
//!
//! Linux が固定したページ (`pin_user_pages`) は、固定した時点の内容の実体で、固定の後で番地を外しても、捨てても、別の番地に移しても変わらない。

use std::ops::Range;
use kome::{AddrWidth, BackingId, BackingOffset, ExitCode, GuestAddr, MapSource, ProcessId, Prot};
use sake_guestmem::region::Region;

use crate::abort::{Abort, state};
use crate::space::{Space, Spaces, guest_range};

/// 固定した内容の一区切り。
#[derive(Debug)]
struct Piece {
    backing: BackingId,
    offset: u64,
    length: u64,
}

/// 固定した内容。[`Spaces::unpin`] で放すまで残る。
#[derive(Debug)]
#[must_use]
pub struct Pinned {
    pieces: Vec<Piece>,
    length: u64,
}

/// 固定した内容を持つプロセスと、放していない固定の数。
#[derive(Debug, Default)]
pub(super) struct Pins {
    holder: Option<ProcessId>,
    open: u64,
}

impl Pinned {
    /// 固定したバイト数。
    #[must_use]
    pub const fn length(&self) -> u64 {
        self.length
    }
}

impl<R: Region> Spaces<R> {
    fn pin_holder(&mut self) -> Result<ProcessId, Abort> {
        if let Some(holder) = self.pins.holder {
            return Ok(holder);
        }
        let holder = self.create(AddrWidth::Bits64)?;
        self.pins.holder = Some(holder);
        Ok(holder)
    }

    /// 固定した内容を放す。最後の固定なら、持つプロセスも終わらせる。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 番地に置いていなければ内容は無くなる @test(sake-process pinned::a_pinned_page_outlives_its_address)
    pub fn unpin(&mut self, pinned: Pinned) -> Result<(), Abort> {
        let holder = self.pins.holder.ok_or(state("固定した内容を持つプロセスが無い"))?;
        for piece in pinned.pieces {
            self.kernel.release_backing(holder, piece.backing)?;
        }
        self.drain(holder)?;
        self.pins.open = self.pins.open.checked_sub(1).ok_or(state("固定の数"))?;
        if self.pins.open == 0 {
            self.kernel.exit_process(holder, ExitCode::new(0))?;
            self.drain(holder)?;
            self.pins.holder = None;
        }
        Ok(())
    }
}

impl<R: Region> Space<'_, R> {
    /// [`Spaces::unpin`] と同じ。
    pub fn unpin(&mut self, pinned: Pinned) -> Result<(), Abort> {
        self.all.unpin(pinned)
    }

    /// 内容を置いてある `range` の内容を固定する。置いていない所があれば `Abort`。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でなく、全てに内容がある @caller
    /// - 後: 返した内容は、範囲を外しても読み書きできる @test(sake-process pinned::a_pinned_page_outlives_its_address)
    pub fn pin(&mut self, &Range { start, end }: &Range<u64>) -> Result<Pinned, Abort> {
        let holder = self.all.pin_holder()?;
        let (mut pieces, mut at) = (Vec::new(), start);
        while at < end {
            let found = self.all.kernel.next_mapping(self.process, GuestAddr::new(at))?.filter(|mapping| mapping.range().start().get() <= at).ok_or(state("内容の無い所を固定する"))?;
            let MapSource::Backing { backing, offset } = found.source() else { return Err(state("内容の無い所を固定する")) };
            let stop = found.range().last().get().saturating_add(1).min(end);
            self.all.kernel.retain_backing(holder, backing)?;
            let skipped = at.wrapping_sub(found.range().start().get());
            pieces.push(Piece { backing, offset: offset.get().wrapping_add(skipped), length: stop.wrapping_sub(at) });
            at = stop;
        }
        self.all.pins.open = self.all.pins.open.saturating_add(1);
        Ok(Pinned { pieces, length: end.wrapping_sub(start) })
    }

    /// 固定した内容を、何も置いていない番地に読み書きできるように置いて、その範囲を答える。[`Space::unmap`] で外す。
    ///
    /// # 契約
    /// - 拒む: `within` に固定した長さの空きが無ければ `None`
    /// - 後: 範囲は固定した内容を見せる @test(sake-process pinned::a_pinned_page_outlives_its_address)
    pub fn show_pinned(&mut self, pinned: &Pinned, within: &Range<u64>) -> Result<Option<Range<u64>>, Abort> {
        let mut base = within.start;
        while let Some(mapping) = self.all.kernel.next_mapping(self.process, GuestAddr::new(base))? {
            if base.checked_add(pinned.length).is_some_and(|end| end <= mapping.range().start().get()) {
                break;
            }
            let Some(next) = mapping.range().last().get().checked_add(1) else { return Ok(None) };
            base = next;
        }
        let Some(end) = base.checked_add(pinned.length).filter(|end| *end <= within.end) else { return Ok(None) };
        let mut at = base;
        for piece in &pinned.pieces {
            let range = at..at.saturating_add(piece.length);
            self.show(&range, (piece.backing, piece.offset), Prot::NONE.with_if(kome::Access::Read, true).with_if(kome::Access::Write, true))?;
            at = range.end;
        }
        Ok(Some(base..end))
    }

    /// 実体 `backing` の `offset` からを `range` に置く。
    fn show(&mut self, range: &Range<u64>, (backing, offset): (BackingId, u64), prot: Prot) -> Result<(), Abort> {
        self.all.kernel.retain_backing(self.process, backing)?;
        let source = MapSource::Backing { backing, offset: BackingOffset::new(offset) };
        self.all.backings.map(&mut self.all.kernel, self.process, guest_range(range)?, source, prot)?;
        self.all.kernel.release_backing(self.process, backing)?;
        Ok(())
    }

    /// `from` の内容を置いてある所を、内容の実体を変えずに、`to` からの同じ所に権限 `prot` で置く。`from` はそのままなので、呼ぶ側が外す。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、行き先は空いている @caller
    /// - 後: 行き先は同じ実体を見せる @test(sake-process pinned::moved_pages_keep_their_contents)
    pub fn alias(&mut self, from: &Range<u64>, to: u64, prot: Prot) -> Result<(), Abort> {
        let mut at = from.start;
        while let Some(mapping) = self.all.kernel.next_mapping(self.process, GuestAddr::new(at))?.filter(|mapping| mapping.range().start().get() < from.end) {
            let (first, stop) = (mapping.range().start().get(), mapping.range().last().get().saturating_add(1));
            let begin = first.max(at);
            let end = stop.min(from.end);
            let target = to.saturating_add(begin.wrapping_sub(from.start));
            let MapSource::Backing { backing, offset } = mapping.source() else { return Err(state("内容の無い対応を移す")) };
            let found = (backing, offset.get().wrapping_add(begin.wrapping_sub(first)));
            self.show(&(target..target.saturating_add(end.wrapping_sub(begin))), found, prot)?;
            if stop <= at {
                break;
            }
            at = stop;
        }
        Ok(())
    }
}
