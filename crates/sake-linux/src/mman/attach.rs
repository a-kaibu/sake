//! System V の共有メモリを番地に置き、外し、置いた範囲の数の変化を覚える。

use std::ops::Range;

use kome::{Access, Prot};
use sake_guestmem::region::Region;
use sake_linux_core::ipc::shm::{Backing, Change};
use sake_process::areas::{Area, Attachment, Kind, Queued, SharedObject, Marks};
use sake_process::space::page_down;

use super::{Layout, PROT_EXEC, PROT_READ, PROT_WRITE, ProcessMemory};
use crate::errno::Errno;
use crate::mman::Failure;

/// `shmat` の番地を切り下げる旗 (`SHM_RND`)。
const ROUND: u32 = 0o20000;
/// 置いてある所を置き換える旗 (`SHM_REMAP`)。
const REMAP: u32 = 0o40000;
/// 読むだけで置く旗 (`SHM_RDONLY`)。
const READ_ONLY: u32 = 0o10000;
/// 実行できるように置く旗 (`SHM_EXEC`)。
const EXECUTE: u32 = 0o100_000;

/// 置く前に決まる、`shmat` の番地と旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    /// 望む番地。0 なら空いた所。
    at: u64,
    flags: u32,
}

impl Placement {
    /// 番地 `at` と旗 `flags` の `shmat`。
    ///
    /// # 契約
    /// - 拒む: ページの境でない番地を `SHM_RND` なしで渡すか、番地が 0 になるのに `SHM_REMAP` なら EINVAL
    /// - 後: 望む番地はページの境 @test(processes_behave_like_linux)
    pub(crate) const fn requested(at: u64, flags: u32) -> Result<Placement, Errno> {
        let rounded = page_down(at);
        if at == 0 && flags & REMAP != 0 || at != rounded && (flags & ROUND == 0 || rounded == 0 && flags & REMAP != 0) {
            return Err(Errno::Invalid);
        }
        // (0 へ丸めた番地は、0 に置くことを頼んでいる)
        Ok(Placement { at: rounded, flags: if at == 0 { flags } else { flags | EXPLICIT } })
    }

    /// 書くことと実行することを頼むか。
    pub(crate) const fn access(self) -> sake_linux_core::ipc::shm::Access {
        sake_linux_core::ipc::shm::Access { write: self.flags & READ_ONLY == 0, execute: self.flags & EXECUTE != 0 }
    }
}

/// 番地を指定した印 (`shmat` の旗の使わないビット)。
const EXPLICIT: u32 = 1 << 31;

/// 置く共有メモリの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Segment {
    pub(crate) id: u32,
    pub(crate) key: u32,
    /// 内容の番号。
    pub(crate) backing: Backing,
    /// ページの境まで広げた大きさ。
    pub(crate) span: u64,
}

/// 対応づける輪の部分。
#[derive(Clone, Copy)]
pub(crate) struct QueueView {
    /// 輪の番号。
    pub(crate) number: u64,
    /// 輪の中の部分。
    pub(crate) part: u32,
    /// `mmap` で部分を指した位置。
    pub(crate) offset: u64,
}

impl<R: Region> ProcessMemory<'_, R> {
    /// `segment` を `placement` に置いて、先頭の番地を返す。内容は触れた時に置く。
    ///
    /// # 契約
    /// - 拒む: 使っている所に `SHM_REMAP` なしで置けば EINVAL。番地の範囲と数の上限は `mmap` と同じ
    /// - 後: 置いた番地 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 場所を空けた後で断る
    pub(crate) fn attach(&mut self, segment: Segment, Placement { at, flags }: Placement) -> Result<u64, Failure> {
        let Segment { id, key, backing, span } = segment;
        let start = if flags & EXPLICIT == 0 { self.place_for(0, span, false)? } else { self.fixed(at, span)? };
        let end = start.saturating_add(span);
        if !self.admits(&(start..end), span, false) {
            return Err(Errno::NoMemory.into());
        }
        if self.layout.areas.overlaps(&(start..end)) {
            if flags & REMAP == 0 {
                return Err(Errno::Invalid.into());
            }
            self.remove(start, end)?;
        }
        let writable = flags & READ_ONLY == 0;
        let mut bits = PROT_READ;
        if writable {
            bits |= PROT_WRITE;
        }
        if flags & EXECUTE != 0 {
            bits |= PROT_EXEC;
        }
        let kind = Kind::Shared(SharedObject::Segment(Attachment { segment: id, content: backing.0, key, base: start, writable }));
        let prot = self.asked(bits);
        self.layout.areas.insert(Area { start, end, prot, kind, locked: false, marks: Marks::default() });
        self.layout.changes.push((backing, Change { opened: 1, closed: 0 }));
        Ok(start)
    }

    /// 輪の部分を、空いた所に `len` バイト置く。内容は触れた時に置く。
    ///
    /// # 契約
    /// - 拒む: 空きが無ければ ENOMEM
    /// - 後: 置いた番地 @test(uring::rings_behave_like_linux)
    pub(crate) fn attach_queue(&mut self, QueueView { number, part, offset }: QueueView, len: u64, bits: u32) -> Result<u64, Failure> {
        if self.layout.areas.count() > self.layout.area_limit {
            return Err(Errno::NoMemory.into());
        }
        let start = self.place_for(0, len, false)?;
        let kind = Kind::Shared(SharedObject::Queue(Queued { number, part, offset, base: start }));
        let prot = self.asked(bits);
        self.layout.areas.insert(Area { start, end: start.saturating_add(len), prot, kind, locked: false, marks: Marks::default() });
        Ok(start)
    }

    /// `shmdt`。番地 `at` に先頭を置いた対応づけの、残っている範囲を全て外す。
    ///
    /// # 契約
    /// - 拒む: そのような範囲が無ければ EINVAL
    /// - 後: 範囲は空き @test(processes_behave_like_linux)
    pub(crate) fn detach(&mut self, at: u64) -> Result<(), Failure> {
        let mut pieces = Vec::new();
        for (_, area) in self.layout.attached() {
            if matches!(area.kind, Kind::Shared(SharedObject::Segment(attached)) if attached.base == at) {
                pieces.push(area.start..area.end);
            }
        }
        if page_down(at) != at || pieces.is_empty() {
            return Err(Errno::Invalid.into());
        }
        for piece in &pieces {
            let piece: &Range<u64> = piece;
            self.remove(piece.start, piece.end)?;
        }
        Ok(())
    }
}

impl Layout {
    /// 置いてある共有メモリの範囲と、その組の番号。
    fn attached(&self) -> Vec<(Backing, Area)> {
        let mut found = Vec::new();
        for area in self.areas.as_slice() {
            if let Kind::Shared(SharedObject::Segment(attached)) = area.kind {
                found.push((Backing(attached.content), *area));
            }
        }
        found
    }

    /// 対応づけている輪の番号。
    pub(crate) fn mapped_queues(&self) -> impl Iterator<Item = u64> + '_ {
        self.areas.as_slice().iter().filter_map(|area| match area.kind {
            Kind::Shared(SharedObject::Queue(mapped)) => Some(mapped.number),
            Kind::Shared(SharedObject::Anonymous { .. } | SharedObject::Segment(_) | SharedObject::File(_)) | Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Absent(_) | Kind::Shown(_) | Kind::Kernel(_) => None,
        })
    }

    /// この区画を写したプロセスで開く対応づけ。
    pub(crate) fn opened_by_copy(&self) -> Vec<(Backing, Change)> {
        let mut changes = Vec::new();
        for (segment, _) in self.attached() {
            changes.push((segment, Change { opened: 1, closed: 0 }));
        }
        changes
    }

    /// この区画を手放すと閉じる対応づけ。
    pub(crate) fn closed_by_end(&self) -> Vec<(Backing, Change)> {
        let mut changes = Vec::new();
        for (segment, _) in self.attached() {
            changes.push((segment, Change { opened: 0, closed: 1 }));
        }
        changes
    }

    /// まだ数えていない変化を取り出す。
    pub(crate) fn take_changes(&mut self) -> Vec<(Backing, Change)> {
        std::mem::take(&mut self.changes)
    }

    /// `range` を外す前に呼ぶ。Linux は、端で分けてから、中の範囲を閉じる。
    pub(super) fn note_removal(&mut self, range: &Range<u64>) {
        for (segment, area) in self.attached() {
            if area.start < range.end && range.start < area.end {
                self.changes.push((segment, Change { opened: cuts(&area, range), closed: 1 }));
            }
        }
    }

    /// `range` の権限を `prot` にする前に呼ぶ。権限の変わる範囲は、端で分ける。
    pub(super) fn note_protection(&mut self, range: &Range<u64>, prot: Prot) {
        for (segment, area) in self.attached() {
            if area.prot != prot && area.start < range.end && range.start < area.end {
                self.changes.push((segment, Change { opened: cuts(&area, range), closed: 0 }));
            }
        }
    }

    /// `range` を書けるようにするとき、初めに当たる、読むだけで置いた共有メモリの番地。
    pub(super) fn read_only_attachment(&self, range: &Range<u64>, prot: Prot) -> Option<u64> {
        if !prot.allows(Access::Write) {
            return None;
        }
        for (_, area) in self.attached() {
            if matches!(area.kind, Kind::Shared(SharedObject::Segment(attached)) if !attached.writable) && area.start < range.end && range.start < area.end {
                return Some(area.start.max(range.start));
            }
        }
        None
    }
}

/// `area` を `range` の端で分ける数。
fn cuts(area: &Area, range: &Range<u64>) -> u64 {
    u64::from(area.start < range.start).saturating_add(u64::from(range.end < area.end))
}
