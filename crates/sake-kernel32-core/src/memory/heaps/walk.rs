//! `HeapWalk`。項目 (`PROCESS_HEAP_ENTRY`) を読み、次の項目を書く。

use sake_mem::guest::Va;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::calls::HEADER;
use super::{Arena, Target, Which, broken};
use crate::cases::Kernel32Case;
use crate::counts::{Grown, Remaining};
use crate::memory::heap::walk::{Area, Entry, Kind, Step, walk};
use crate::memory::regions::Region;

const NO_MORE_ITEMS: WinError = WinError::code::<259>();
const REGION: u16 = 0x0001;
const UNCOMMITTED: u16 = 0x0002;
const BUSY: u16 = 0x0004;

/// 項目の長さと、欄の始まり。
const fn sizes(word: Word) -> (usize, usize) {
    match word {
        Word::Narrow => (28, 4),
        Word::Wide => (40, 8),
    }
}

fn kind_of(flags: u16) -> Kind {
    let has = |bit: u16| (flags & bit != 0).then_some(());
    has(REGION).map(|()| Kind::Region).or_else(|| has(UNCOMMITTED).map(|()| Kind::Uncommitted)).or_else(|| has(BUSY).map(|()| Kind::Busy)).absent(Absent::Unset, Kind::Free)
}

/// ゲストの番地に触れない失敗は測っていない。
fn untouched(halt: Halt) -> Halt {
    match halt {
        Halt::Fault(_) => Halt::Refused(Kernel32Case::UnreadableWritableMemory.into()),
        Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_) => halt,
    }
}

fn put(bytes: &mut [u8], at: usize, value: &[u8]) -> Result<(), Halt> {
    bytes.get_mut(at..).and_then(|tail| tail.get_mut(..value.len())).ok_or(broken("項目が短い"))?.copy_from_slice(value);
    Ok(())
}

fn encode(bytes: &mut [u8], word: Word, found: Entry, areas: &[Area]) -> Result<(), Halt> {
    let (_, fields) = sizes(word);
    bytes.fill(0);
    let flags = match found.kind {
        Kind::Region => REGION,
        Kind::Busy => BUSY,
        Kind::Free => 0,
        Kind::Uncommitted => UNCOMMITTED,
    };
    put(bytes, 0, &found.at.to_le_bytes())?;
    put(bytes, fields, &found.size.to_le_bytes())?;
    let [overhead, ..] = found.overhead.to_le_bytes();
    put(bytes, fields.saturating_add(4), &[overhead, found.region])?;
    put(bytes, fields.saturating_add(6), &flags.to_le_bytes())?;
    if found.kind == Kind::Region {
        let area = areas.get(usize::from(found.region)).ok_or(broken("歩く領域が無い"))?;
        let union = fields.saturating_add(8);
        let pointers = union.saturating_add(8);
        let stride = match word {
            Word::Narrow => 4,
            Word::Wide => 8,
        };
        put(bytes, union, &Remaining { total: area.committed, done: area.base }.left().to_le_bytes())?;
        put(bytes, union.saturating_add(4), &Remaining { total: area.end, done: area.committed }.left().to_le_bytes())?;
        put(bytes, pointers, &Region { base: area.base, len: area.header }.clamped_end().to_le_bytes())?;
        put(bytes, Grown { len: pointers, more: stride }.total(), &area.end.to_le_bytes())?;
    }
    Ok(())
}

impl Arena<'_> {
    /// `HeapWalk`。
    ///
    /// `lpData` が NULL なら初めの項目、他はその次の項目を書く。項目は領域 (`REGION`)・使っているブロック
    /// (`BUSY`)・空いた範囲・確定していない範囲 (`UNCOMMITTED_RANGE`) (guest/heaplock.golden)。
    ///
    /// # Errors
    /// 触れない項目と、歩く間に変わったヒープは [`Halt::Refused`]。
    pub fn heap_walk(&mut self, heap: u32, entry: Va) -> Result<Answer, Halt> {
        let which = self.heaps.which(Target { heap, flags: 0 })?;
        let word = self.word;
        let (length, fields) = sizes(word);
        let mut bytes = vec![0_u8; length];
        self.guest().read_into(entry, &mut bytes).map_err(untouched)?;
        let data = bytes.first_chunk().copied().map(u32::from_le_bytes).ok_or(broken("項目が短い"))?;
        let flags = bytes.get(fields.saturating_add(6)..).and_then(|tail| tail.first_chunk()).copied().map(u16::from_le_bytes).ok_or(broken("項目が短い"))?;
        let previous = (data != 0).then_some((data, kind_of(flags)));
        let (blocks, areas) = match which {
            Which::Process => (&self.heaps.process, self.heaps.process.areas()),
            Which::Made(handle) => {
                let made = self.heaps.made.get(&handle).ok_or(broken("作ったヒープでない"))?;
                let first = Area { base: handle, header: HEADER, committed: made.reserved.committed, end: made.reserved.end };
                let mut areas = vec![first];
                areas.extend(made.heap.areas());
                (&made.heap, areas)
            }
        };
        let found = match walk(blocks, &areas, previous) {
            Step::Next(found) => found,
            Step::Done => return Ok(Answer::fail(NO_MORE_ITEMS, FALSE)),
            Step::Stale => return Err(Halt::Refused(Kernel32Case::HeapWalkStaleEntry.into())),
        };
        encode(&mut bytes, word, found, &areas)?;
        self.guest().write(entry, &bytes).map_err(untouched)?;
        Ok(Answer::new(TRUE))
    }
}
