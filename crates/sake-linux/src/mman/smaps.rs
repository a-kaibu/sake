//! `/proc/<番号>/smaps` の内容と、`mmap`・`madvise` の指定の記録。

use std::ops::Range;

use sake_num::{Absent, OrAbsent as _};
use sake_files::Mapped;
use sake_guestmem::region::Region;
use sake_linux_core::remap::Hinted;
use sake_linux_core::smaps::{Block, Flag, Share, shared_among};
use sake_ordered::BTreeMap;
use sake_process::areas::{Area, Content, Dumping, HugePages, Kind, KernelPage, Copying, Marking, Marks, Merging, Wiping, Reading, Reservation};

use super::listed::{Entry, vsyscall_line};
use super::{MAP_NORESERVE, MAP_STACK, ProcessMemory};
use crate::abi::Abi;
use crate::end::End;
use crate::machine::x64::vsyscall;

/// 分け合う内容ごとの、全ての対応づけの置いた範囲 (内容の中の位置)。
#[derive(Default)]
pub(crate) struct Mappers(BTreeMap<Content, Vec<Range<u64>>>);

/// `mmap` の旗 `flags` の記録。
pub(super) const fn asked_marks(flags: u32) -> Marks {
    let reservation = if flags & MAP_NORESERVE == 0 { Reservation::Counted } else { Reservation::Uncounted };
    let huge = if flags & MAP_STACK == 0 { HugePages::Plain } else { HugePages::Unwanted };
    Marks { accounted: false, reservation, reading: Reading::Plain, huge, dumping: Dumping::Kept, merging: Merging::Never, copying: Copying::Copied, wiping: Wiping::Kept }
}

/// `madvise` の指定の付ける記録。
pub(super) const fn marking(hinted: Hinted) -> Marking {
    match hinted {
        Hinted::Normal => Marking::Reading(Reading::Plain),
        Hinted::Random => Marking::Reading(Reading::Random),
        Hinted::Sequential => Marking::Reading(Reading::Sequential),
        Hinted::Mergeable => Marking::Merging(Merging::Asked),
        Hinted::Unmergeable => Marking::Merging(Merging::Never),
        Hinted::HugeWanted => Marking::HugePages(HugePages::Wanted),
        Hinted::HugeUnwanted => Marking::HugePages(HugePages::Unwanted),
        Hinted::Undumped => Marking::Dumping(Dumping::Left),
        Hinted::DontFork => Marking::Copying(Copying::Skipped),
        Hinted::DoFork => Marking::Copying(Copying::Copied),
        Hinted::WipeOnFork => Marking::Wiping(Wiping::Wiped),
        Hinted::KeepOnFork => Marking::Wiping(Wiping::Kept),
        Hinted::Dumped => Marking::Dumping(Dumping::Kept),
    }
}

impl<R: Region> ProcessMemory<'_, R> {
    /// このメモリの分け合う所の置いた範囲を `mappers` に足す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 分け合う所の置いた範囲が、内容の中の位置で足される @test(processes_behave_like_linux)
    pub(crate) fn add_mappers(&self, mappers: &mut Mappers) -> Result<(), End> {
        for area in self.layout.areas.as_slice() {
            let Kind::Shared(shared) = area.kind else { continue };
            for placed in self.space.placed_between(&(area.start..area.end))? {
                let (content, start) = shared.content(placed.start);
                mappers.0.entry(content).or_default().push(start..start.saturating_add(placed.end.saturating_sub(placed.start)));
            }
        }
        Ok(())
    }

    /// `/proc/<番号>/smaps` の内容。`mappers` は全ての空間の分け合う所、`file` は写したファイルの番号の今の様子。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 対応の並びの行ごとに、置いたページの量と旗が続く @test(processes_behave_like_linux)
    pub(crate) fn listed_with_sizes(&self, mappers: &Mappers, mut file: impl FnMut(u32) -> Result<Mapped, End>) -> Result<Vec<u8>, End> {
        let mut text = Vec::new();
        for entry in self.layout.entries() {
            text.extend(self.layout.line(&entry, &mut file)?);
            text.extend(self.block(&entry, mappers)?.text());
        }
        if self.layout.abi == Abi::X64 {
            text.extend(vsyscall_line());
            text.extend(Block { size: vsyscall::LEN, share: Share::default(), anonymous: false, locked: false, flags: vec![Flag::MayExecute] }.text());
        }
        Ok(text)
    }

    /// 範囲 `entry` の量と旗。
    fn block(&self, entry: &Entry, mappers: &Mappers) -> Result<Block, End> {
        let &Entry { area, start, end, .. } = entry;
        let mut placed = Vec::new();
        for range in self.space.placed_between(&(start..end))? {
            placed.push(range);
        }
        let share = match area.kind {
            Kind::Shared(shared) => {
                let own: Vec<Range<u64>> = placed.iter().map(|range| {
                    let (_, start) = shared.content(range.start);
                    start..start.saturating_add(range.end.saturating_sub(range.start))
                }).collect();
                let all = mappers.0.get(&shared.content(start).0).map(Vec::as_slice).absent(Absent::NotFound, own.as_slice());
                shared_among(&own, all)
            }
            Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Absent(_) | Kind::Shown(_) | Kind::Kernel(_) => {
                let bytes = placed.iter().fold(0_u64, |total, range| total.saturating_add(range.end.saturating_sub(range.start)));
                Share { shared: 0, own: bytes, proportional: bytes }
            }
        };
        let anonymous = !matches!(area.kind, Kind::Shared(_) | Kind::Shown(_) | Kind::Kernel(_));
        Ok(Block { size: end.saturating_sub(start), share, anonymous, locked: area.locked, flags: flags(entry) })
    }
}

/// 範囲 `entry` の `VmFlags`。
fn flags(entry: &Entry) -> Vec<Flag> {
    let &Entry { area: Area { kind, marks, locked, .. }, rights, .. } = entry;
    let may_write = match kind {
        Kind::Shared(shared) => shared.may_write(),
        Kind::Kernel(KernelPage::Data) => false,
        Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Absent(_) | Kind::Shown(_) | Kind::Kernel(KernelPage::Code) => true,
    };
    let kernel_data = kind == Kind::Kernel(KernelPage::Data);
    let fixed = matches!(kind, Kind::Kernel(_));
    let set = [
        (rights.read, Flag::Read),
        (rights.write, Flag::Write),
        (rights.execute, Flag::Execute),
        (rights.shared && may_write, Flag::Shared),
        (true, Flag::MayRead),
        (may_write && !kernel_data, Flag::MayWrite),
        (!kernel_data, Flag::MayExecute),
        (rights.shared, Flag::MayShare),
        (kind == Kind::Stack, Flag::GrowsDown),
        (kernel_data, Flag::Frames),
        (locked, Flag::Locked),
        (kernel_data, Flag::Device),
        (marks.reading == Reading::Sequential, Flag::Sequential),
        (marks.reading == Reading::Random, Flag::Random),
        (marks.copying == Copying::Skipped, Flag::DontCopy),
        (fixed, Flag::Fixed),
        (marks.accounted, Flag::Accounted),
        (marks.reservation == Reservation::Uncounted, Flag::Unreserved),
        (marks.wiping == Wiping::Wiped, Flag::WipeOnFork),
        (marks.dumping == Dumping::Left || kernel_data, Flag::Undumped),
        (marks.huge == HugePages::Wanted, Flag::HugeWanted),
        (marks.huge == HugePages::Unwanted, Flag::HugeUnwanted),
        (marks.merging == Merging::Asked, Flag::Mergeable),
    ];
    set.into_iter().filter_map(|(held, flag)| held.then_some(flag)).collect()
}
