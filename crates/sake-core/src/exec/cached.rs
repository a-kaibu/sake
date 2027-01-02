//! 32 ビットの命令の解読を覚える参照実行器。翻訳をしないホストで Linux のプログラムを動かすときに使う。

use sake_cpu::exec::{Gate, Ran, Remembered};
use sake_cpu::Cpu;
use sake_guestmem::region::VecRegion;
use sake_isa::Addr64;
use sake_mem::mem::Memory;
use sake_meter::Meter;

use super::{Executor, Reference};

/// 解読を覚える参照実行器。32 ビットの他は [`Reference`] と同じ。
#[derive(Default)]
pub struct Cached {
    decoded: Remembered,
}

impl Executor for Cached {
    const METERED: bool = false;

    type Region = VecRegion;

    fn begin(&mut self) -> VecRegion {
        VecRegion::default()
    }

    fn blocks(_: &VecRegion) -> Option<u32> {
        None
    }

    #[flux_rs::spec(fn<R>(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64, &mut R) -> Result<Ran, &str>)]
    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
        let ran = self.decoded.run(cpu, memory, gate, budget);
        meter.steps(ran.steps);
        Ok(ran)
    }

    fn blocks_x64(_: &VecRegion) -> Option<u32> {
        None
    }

    #[flux_rs::spec(fn<R>(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64, &mut R) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64_into<R: Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64, meter: &mut R) -> Result<sake_x64::exec::Ran, &'static str> {
        Reference.run_x64_into(cpu, memory, gate, budget, meter)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        None
    }

    fn counts(&self) -> Option<sake_meter::jit::Stats> {
        None
    }

    fn identity(&self) -> String {
        Reference.identity()
    }
}
