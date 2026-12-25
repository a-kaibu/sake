//! 64 ビットのブロック ([`sake_wasm::wide`]) の wasmi の実行器。

use core::marker::PhantomData;

use sake_guestmem::WidePage;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::RegionSource;
use sake_guestmem::tlb::{TLB_SLOTS, WIDE_ENTRY_BYTES};
use sake_isa::Addr64;
use sake_wasm::abi::{Bases, Running, Slot};
use sake_wasm::batch::Batch;
use sake_wasm::dispatch::{Chain, Loader};
use sake_wasm::wide::dispatch::{Arch, Called, Engine};
use sake_wasm::wide::{abi, answer};
use wasmi::{Caller, Error, Linker};

use crate::machine::{Block, Failure, Machine, Outcome, Placed, Scratch, Setup, WasmiRegion, suspend};

/// 一つの欄も当たらない、速い経路の表の一項目 (印 1 はどの頁の先頭とも等しくない)。
const NEVER: [u8; 24] = [1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
const _: () = assert!(WIDE_ENTRY_BYTES == 24, "NEVER は表の一項目");
/// `env.guest` の中の領域の始まり。
const REGION_AT: u32 = 1 << 17;
const _: () = assert!(TLB_SLOTS * WIDE_ENTRY_BYTES <= REGION_AT, "表の写しは領域の前に収める");

impl Placed for Addr64 {
    const SCRATCH: Scratch = Scratch { at: abi::SCRATCH, bytes: abi::SCRATCH_BYTES };

    /// 64 ビットのブロックは、走っている間、次の命令の番地の欄に自分の先頭を持つ。
    fn running(machine: &Machine) -> Result<Addr64, Failure> {
        machine.word64(abi::NEXT).map(Addr64::new)
    }
}

/// 知らない番号の演算の呼び出し (wasmi の誤りに包んで止める)。
#[derive(Debug)]
struct Unknown(u32);

impl core::fmt::Display for Unknown {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "知らない演算の番号 {}", self.0)
    }
}

impl core::error::Error for Unknown {}

impl wasmi::errors::HostError for Unknown {}

/// wasmi の上の、CPU `I` のブロックの実行器。
pub struct Wasmi<I> {
    machine: Machine,
    isa: PhantomData<fn() -> I>,
}

/// メモリと演算の import を定義する。
///
/// # 契約
/// - 拒む: wasmi が import を定義できなければ失敗
/// - 後: linker に、読み書きで中断する `env.load`・`env.store` と、[`answer`] で答える `env.compute` を定義した
/// - 変える: linker
/// - 失敗: 変えうる linker — 作りかけの linker は呼び出し側が捨てる
fn define<I: Arch>(linker: &mut Linker<()>) -> Result<(), Failure> {
    for (name, load) in [("load", true), ("store", false)] {
        linker.func_wrap("env", name, move |_: Caller<'_, ()>, addr: i64, size: i32| -> Result<i32, Error> { suspend(load, Addr64::new(addr.cast_unsigned()), size) })?;
    }
    linker.func_wrap("env", "compute", |code: i32, a: i64, b: i64, c: i64| -> Result<i64, Error> {
        let code = code.cast_unsigned();
        answer::<I>(code, a.cast_unsigned(), b.cast_unsigned(), c.cast_unsigned()).map(u64::cast_signed).ok_or_else(|| Error::host(Unknown(code)))
    })?;
    Ok(())
}

impl<I: Arch> Wasmi<I> {
    /// 何も読み込んでいない実行器。
    ///
    /// # 契約
    /// - 拒む: wasmi が記憶・表・import を作れなければ失敗
    /// - 後: 何も読み込んでいない実行器 @test(x64_runs_match_the_reference_at_every_budget)
    pub fn new() -> Result<Wasmi<I>, Failure> {
        let machine = Machine::new(Setup { never: &NEVER, region_at: REGION_AT, chain: sake_wasm::chain::wide_module::<I>, exports: &[sake_wasm::chain::EXPORT], define: define::<I> })?;
        Ok(Wasmi { machine, isa: PhantomData })
    }
}

impl<I> RegionSource for Wasmi<I> {
    type Region = WasmiRegion;

    fn region(&mut self) -> WasmiRegion {
        self.machine.region()
    }
}

impl<I> Loader<Addr64> for Wasmi<I> {
    type Module = Block;
    type Error = Failure;

    fn instantiate(&mut self, batch: &Batch) -> Result<Vec<Block>, Failure> {
        self.machine.instantiate(batch)
    }

    fn link(&mut self, slot: Slot, start: Addr64, module: &Block) -> Result<(), Failure> {
        self.machine.link(slot, &start.get().to_le_bytes(), *module)
    }

    fn unlink(&mut self) {
        self.machine.unlink();
    }

    fn release(&mut self, _module: Block) {
        self.machine.release();
    }

    ///
    /// 篩型で絞らない: バイト数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    fn held(&self) -> usize {
        self.machine.held()
    }
}

impl<I: Arch> Engine<I> for Wasmi<I> {
    ///
    /// 篩型で絞らない: 実行量はどの値でも
    #[flux_rs::spec(fn<B>(&mut Self, &Block, &mut I::Cpu, &mut B, u64, Running<Addr64, WidePage>, &Chain<Addr64, WidePage>) -> Result<Called, Failure>)]
    fn call<B: Backing<Addr64, WidePage>>(&mut self, module: &Block, cpu: &mut I::Cpu, bus: &mut B, budget: u64, code: Running<Addr64, WidePage>, chain: &Chain<Addr64, WidePage>) -> Result<Called, Failure> {
        let bases = Bases { tlb: 0, region: REGION_AT };
        self.machine.state_write(0, I::encode(cpu, bases).as_ref())?;
        let Outcome { code, unlinked, .. } = self.machine.run(*module, budget, bus, code, chain)?;
        let mut state = I::BLANK;
        self.machine.state_read(0, state.as_mut())?;
        let steps = I::decode_state(&state, cpu).ok_or(Failure::State)?;
        Ok(Called { code, steps, unlinked })
    }
}
