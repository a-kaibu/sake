//! 命令を数えて伝える実行器と、借りた実行器。

use super::*;

/// 計測器 `meter` を持つ実行器: 命令は `inner` が実行し、実行統括と実行器の枠を `meter` に伝える。
#[derive(Debug)]
pub struct Metered<X, R> {
    /// 命令を実行するもの。
    pub inner: X,
    /// 計測器。
    pub meter: R,
}

impl<X: Executor, R: Meter> Executor for Metered<X, R> {
    const METERED: bool = true;

    type Region = X::Region;

    fn begin(&mut self) -> X::Region {
        self.inner.begin()
    }

    fn blocks(region: &X::Region) -> Option<u32> {
        X::blocks(region)
    }

    #[flux_rs::spec(fn(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64) -> Result<Ran, &str>)]
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64) -> Result<Ran, &'static str> {
        self.inner.run_into(cpu, memory, gate, budget, &mut self.meter)
    }

    #[flux_rs::spec(fn<N>(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64, &mut N) -> Result<Ran, &str>)]
    fn run_into<N: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut N) -> Result<Ran, &'static str> {
        self.inner.run_into(cpu, memory, gate, budget, meter)
    }

    fn blocks_x64(region: &X::Region) -> Option<u32> {
        X::blocks_x64(region)
    }

    #[flux_rs::spec(fn<N>(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64, &mut N) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64_into<N: Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64, meter: &mut N) -> Result<sake_x64::exec::Ran, &'static str> {
        self.inner.run_x64_into(cpu, memory, gate, budget, meter)
    }

    #[flux_rs::spec(fn(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64) -> Result<sake_x64::exec::Ran, &'static str> {
        self.inner.run_x64_into(cpu, memory, gate, budget, &mut self.meter)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        Some(&mut self.meter)
    }

    fn counts(&self) -> Option<sake_meter::jit::Stats> {
        self.inner.counts()
    }

    fn identity(&self) -> String {
        self.inner.identity()
    }
}

impl<E: Executor + ?Sized> Executor for &mut E {
    const METERED: bool = E::METERED;

    type Region = E::Region;

    fn begin(&mut self) -> E::Region {
        (**self).begin()
    }

    fn blocks(region: &E::Region) -> Option<u32> {
        E::blocks(region)
    }

    #[flux_rs::spec(fn(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64) -> Result<Ran, &str>)]
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64) -> Result<Ran, &'static str> {
        (**self).run(cpu, memory, gate, budget)
    }

    #[flux_rs::spec(fn<R>(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64, &mut R) -> Result<Ran, &str>)]
    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
        (**self).run_into(cpu, memory, gate, budget, meter)
    }

    fn blocks_x64(region: &E::Region) -> Option<u32> {
        E::blocks_x64(region)
    }

    #[flux_rs::spec(fn<R>(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64, &mut R) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64_into<R: Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64, meter: &mut R) -> Result<sake_x64::exec::Ran, &'static str> {
        (**self).run_x64_into(cpu, memory, gate, budget, meter)
    }

    #[flux_rs::spec(fn(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64) -> Result<sake_x64::exec::Ran, &'static str> {
        (**self).run_x64(cpu, memory, gate, budget)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        (**self).meter()
    }

    fn counts(&self) -> Option<sake_meter::jit::Stats> {
        (**self).counts()
    }

    fn identity(&self) -> String {
        (**self).identity()
    }
}
