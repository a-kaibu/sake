//! 失敗する実行器と、止まり方の試験。

use sake_wasm::fusion::MultiplyAdd;
use sake_wasm::region::Regions;
use sake_cpu::exec::BlockLimit;
use sake_guestmem::WidePage;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::RegionSource;
use sake_harness::Rng;
use sake_harness::wide::CODE;
use sake_isa::Addr64;
use sake_ssa::x64::X64;
use sake_wasm::abi::Running;
use sake_wasm::dispatch::{Broken, Chain, Limits, Loader};
use sake_wasm::wide::dispatch::{Called, Engine, Profile, WideTranslator};
use sake_wasmi::wide::Wasmi;
use sake_wasmi::{Block, WasmiRegion};
use sake_x64::exec::Exit;
use sake_x64::{Cpu, Reg};
use crate::wide_pair::{jit, memory};
use crate::wide_ram::Paged;
use super::{calling_loop, program};

/// 何も読み込めない実行器。
pub(super) struct Failing(Wasmi<X64>);

impl RegionSource for Failing {
    type Region = WasmiRegion;

    fn region(&mut self) -> WasmiRegion {
        self.0.region()
    }
}

impl Loader<Addr64> for Failing {
    type Module = Block;
    type Error = &'static str;

    fn instantiate(&mut self, _: &sake_wasm::batch::Batch) -> Result<Vec<Block>, &'static str> {
        Err("読み込めない")
    }

    fn link(&mut self, _: sake_wasm::abi::Slot, _: Addr64, _: &Block) -> Result<(), &'static str> {
        Ok(())
    }

    fn unlink(&mut self) {}

    fn unlink_slot(&mut self, _slot: sake_wasm::abi::Slot) {}

    fn release(&mut self, _: Block) {}

    fn held(&self) -> usize {
        0
    }
}

impl Engine<X64> for Failing {
    const SHARES_GUEST: bool = false;

    fn multiply_add(&mut self) -> MultiplyAdd {
        self.0.multiply_add()
    }

    fn call<B: Backing<Addr64, WidePage>>(&mut self, _: &Block, _: &mut Cpu, _: &mut B, _: u64, _: Running<Addr64, WidePage>, _: &Chain<Addr64, WidePage>) -> Result<Called, &'static str> {
        Err("呼べない")
    }
}

/// 実行器が失敗したら、その理由で止まり、完了した命令の分だけ進んでいる。
#[test]
pub(super) fn a_failing_wide_engine_stops_the_run_with_its_error() {
    let mut failing = WideTranslator::<X64, Failing, Block>::new(Failing(Wasmi::new().unwrap()), Profile { translate_after: 1, ..Profile::OPTIMIZING }, Limits::DEFAULT);
    let region = failing.engine_mut().region();
    let mut memory = Paged::new(region, &memory::<X64>(&mut Rng::new(1), &[0x48, 0xFF, 0xC0, 0xEB, 0xFB]), false, false);
    let mut cpu = Cpu::new(CODE);
    // 一周目 (inc rax; jmp) は参照実行器が実行し、二周目に翻訳して失敗する。
    assert_eq!(failing.run(&mut cpu, &mut memory, None, 100), Err(Broken::Engine("読み込めない")));
    assert_eq!((cpu.reg(Reg::Rax), cpu.rip), (1, CODE));
}

/// 翻訳した後でも、TF が立っていれば一命令ごとに止まる。
#[test]
pub(super) fn a_trap_flag_stops_after_every_instruction() {
    let mut pair = program(jit(0, Limits::DEFAULT), &calling_loop(), true);
    pair.cpu.set_reg(Reg::Rcx, 10);
    pair.run("TF の前", None, 35);
    let flags = pair.cpu.flags.bits();
    for _ in 0..7 {
        pair.cpu.flags = sake_cpu::Flags::from_bits(flags | sake_cpu::Flags::TF);
        let ran = pair.run("TF", None, 100);
        assert_eq!((ran.steps, ran.exit), (1, Exit::Trap(sake_x64::inst::Trap::SingleStep)));
    }
}

/// ブロックの命令の数の上限は、翻訳したブロックも参照実行器の区切りも守る。
#[test]
pub(super) fn x64_block_limits_hold() {
    let code = [0x48, 0xFF, 0xC0].repeat(20);
    for (limit, regions) in [1, 3, 7].into_iter().flat_map(|limit| [(limit, Regions::Single), (limit, Regions::Joined)]) {
        let profile = Profile { block_limit: BlockLimit::new(limit).unwrap(), translate_after: 1, batch_after: 1, regions };
        let mut pair = program(WideTranslator::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT), &code, true);
        for _ in 0..3 {
            pair.cpu.rip = CODE;
            assert_eq!(pair.run("上限", None, 100).steps, 20);
        }
        // まとめた形では、置くブロックの数は領域の大きさで変わる。
        if regions == Regions::Single {
            assert_eq!(pair.jit.blocks(), 20usize.div_ceil(limit));
        }
    }
}
