//! 仮想メモリとヒープの処理に渡す、一つのプロセスの kome とメモリの口。

use sake_kernel32_core::memory::space::Gap;
use core::ops::Range;
use kome::{BackingId, BackingOffset, GuestRange, MapSource, PageSize, ProcessId, ProcessPhase, Prot, Resource};
use sake_kernel32_core::memory::counters::{Shrink, Usage};
use sake_kernel32_core::memory::regions::Region;
use sake_kernel32_core::memory::space::{Mapped, Mapper};
use sake_kernel32_core::memory::views::Source;
use sake_winapi::step::Halt;

use super::RECORDING;
use crate::end::{Broken, End, or_limit};
use crate::guest::Va;
use crate::win::Env;

/// kome のマッピングを置く・外す口。返した量はプロセスのメモリの量の覚えに数える。
pub(in crate::win) struct Maps<'a, 'e> {
    env: &'a mut Env<'e>,
    process: ProcessId,
    usage: &'a mut Usage,
}

fn halted(end: End) -> Halt {
    match end {
        End::Limit(resource) => Halt::Exhausted(resource),
        End::Broken(broken) => Halt::Broken(broken),
        End::Exited { .. } | End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Host(_) => {
            Halt::Broken(Broken::State("仮想メモリの操作が、障害でも上限でもない訳で終わった"))
        }
    }
}

fn narrow(addr: kome::GuestAddr) -> Result<u32, Halt> {
    u32::try_from(addr.get()).map_err(|_| Halt::Broken(Broken::State("32 ビットに収まらないマッピング")))
}

fn range_of(region: Region) -> Result<GuestRange, Halt> {
    Va::new(region.base).range(u64::from(region.len)).ok_or(Halt::Broken(Broken::State("長さ 0 の範囲")))
}

impl<'a, 'e> Maps<'a, 'e> {
    pub(in crate::win) const fn new(env: &'a mut Env<'e>, process: ProcessId, usage: &'a mut Usage) -> Self {
        Self { env, process, usage }
    }
}

sake_winapi::forward_memory!(Maps<'_, '_>, env);

impl Mapper for Maps<'_, '_> {
    fn find_free(&mut self, Gap { len, align, within }: Gap) -> Result<Option<u32>, Halt> {
        let align = PageSize::new(u64::from(align)).ok_or(Halt::Broken(Broken::State("確保の境")))?;
        self.env.kernel.find_free(self.process, u64::from(len), align, range_of(within)?)?.map(narrow).transpose()
    }

    fn next(&mut self, at: u32) -> Result<Option<Mapped>, Halt> {
        let Some(mapping) = self.env.kernel.next_mapping(self.process, Va::new(at).kome())? else { return Ok(None) };
        let backed = matches!(mapping.source(), MapSource::Backing { .. });
        Ok(Some(Mapped { first: narrow(mapping.range().start())?, last: narrow(mapping.range().last())?, prot: mapping.prot(), backed }))
    }

    fn reserve(&mut self, region: Region) -> Result<Result<(), Resource>, Halt> {
        self.env.reserve(&RECORDING, self.process, Va::new(region.base), u64::from(region.len)).map_err(halted)
    }

    fn commit(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        self.env.commit(&RECORDING, self.process, Va::new(region.base), region.len, prot).map_err(halted)
    }

    fn unmap(&mut self, region: Region) -> Result<(), Halt> {
        self.env.unmap(&RECORDING, self.process, range_of(region)?)?;
        Ok(())
    }

    fn give_back(&mut self, region: Region) -> Result<(), Halt> {
        if self.env.kernel.process_phase(self.process) != Ok(ProcessPhase::Alive) {
            return Ok(());
        }
        let before = self.env.kernel.mapped_bytes(self.process)?;
        Mapper::unmap(self, region)?;
        let after = self.env.kernel.mapped_bytes(self.process)?;
        self.usage.note(Shrink { before, after });
        Ok(())
    }

    fn protect(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        Ok(or_limit(self.env.protect(self.process, range_of(region)?, prot)).map_err(halted)?.map(|_| ()))
    }

    fn show(&mut self, process: ProcessId, region: Region, source: Source, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        let source = MapSource::Backing { backing: source.backing, offset: BackingOffset::new(u64::from(source.offset)) };
        Ok(or_limit(self.env.map(&RECORDING, process, range_of(region)?, source, prot)).map_err(halted)?.map(|_| ()))
    }

    fn uncover(&mut self, process: ProcessId, region: Region) -> Result<(), Halt> {
        self.env.unmap(&RECORDING, process, range_of(region)?)?;
        Ok(())
    }

    fn shown(&mut self, page: u32) -> Result<Option<BackingId>, Halt> {
        let mapping = self.env.kernel.mapping_at(self.process, Va::new(page).kome())?.ok_or(Halt::Broken(Broken::State("見え方の中に穴がある")))?;
        Ok(match mapping.source() {
            MapSource::Reserved => None,
            MapSource::Backing { backing, .. } => Some(backing),
        })
    }

    fn unwritten(&mut self, pages: Range<u32>) -> (bool, u32) {
        self.env.copies().unwritten_run(self.process, &pages)
    }
}
