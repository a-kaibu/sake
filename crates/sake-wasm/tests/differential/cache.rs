//! コードキャッシュの同一性と寿命: 同じ統括を別のメモリに使う、境界を変える、同じ実体を別の
//! アドレスから書き換える、何度も翻訳し直す。どれも参照実行器と同じに動き、実行器が持つ module は
//! 上限を超えない。

use proptest::prelude::*;
use sake_cpu::Reg;
use sake_cpu::exec::{Bus, Exit, Gate};
use sake_wasm::dispatch::{Engine, Loader, Limits};

use super::harness::{ALIAS, CODE, Wasmi, jit, program, same};

/// 同じアドレス・同じ世代の二つのメモリに同じ統括を使っても、二つ目のメモリの命令を実行する。
#[test]
fn another_memory_with_the_same_generations_is_translated_again() {
    let mut translator = jit(Limits::DEFAULT);
    let (mut first, cpu) = program(&[0x40, 0xF4]);
    first.space = 1;
    assert_eq!(same(&mut translator, &first, cpu, None).1.reg(Reg::Eax), 1);
    let (mut second, cpu) = program(&[0x48, 0xF4]);
    second.space = 2;
    assert_eq!(first.generation_of(CODE), second.generation_of(CODE));
    assert_eq!(same(&mut translator, &second, cpu, None).1.reg(Reg::Eax), 0xFFFF_FFFF);
}

/// 印を持たないメモリ ([`sake_guestmem::backing::Backing::stamp`] が `None`) では、前の実行で確かめたブロックも
/// 頁の世代を数え直す: 実行の間に書き換えた命令を実行する。
#[test]
fn a_memory_without_a_stamp_rechecks_every_block() {
    let mut translator = jit(Limits::DEFAULT);
    let (mut ram, cpu) = program(&[0x40, 0xF4]);
    ram.space = 1;
    ram.stampless = true;
    assert_eq!(same(&mut translator, &ram, cpu, None).1.reg(Reg::Eax), 1);
    ram.store(CODE, &[0x48]).unwrap();
    assert_eq!(same(&mut translator, &ram, cpu, None).1.reg(Reg::Eax), 0xFFFF_FFFF);
}

/// 翻訳したブロックの途中に境界を置くと、統括は参照実行器と同じ所で止まる。
#[test]
fn a_new_gate_inside_a_translated_block_is_respected() {
    // INC EAX ×3、HLT。
    let mut translator = jit(Limits::DEFAULT);
    let (mut ram, cpu) = program(&[0x40, 0x40, 0x40, 0xF4]);
    ram.space = 1;
    same(&mut translator, &ram, cpu, None);
    let gate = Gate { first: CODE.wrapping_add(2), last: CODE.wrapping_add(2) };
    let (_, stopped) = same(&mut translator, &ram, cpu, Some(gate));
    assert_eq!(stopped.eip, CODE.wrapping_add(2));
    assert_eq!(stopped.reg(Reg::Eax), 2);
}

/// 同じ実体の別名から、実行中のブロックの次の命令を書き換えると、書き換えた後の命令を実行する。
#[test]
fn a_write_through_an_alias_rewrites_the_running_block() {
    // mov byte [ALIAS+7], 0x40 (7 バイト) で、CODE+7 の NOP を INC EAX にする。HLT。
    let at = ALIAS.wrapping_add(7).to_le_bytes();
    let code = [0xC6, 0x05, at[0], at[1], at[2], at[3], 0x40, 0x90, 0xF4];
    let (mut ram, cpu) = program(&code);
    ram.space = 1;
    ram.alias = Some(sake_harness::Alias { page: ALIAS, of: CODE });
    let mut translator = jit(Limits::DEFAULT);
    let (_, done) = same(&mut translator, &ram, cpu, None);
    assert_eq!(done.reg(Reg::Eax), 1);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// 自分の命令を書き換えて何度も翻訳し直しても、実行器が持つ module のバイト数は上限を超えない。
    #[test]
    fn retranslating_many_times_keeps_the_held_code_within_the_limit(rounds in 50u32..400, bytes in 2_000usize..20_000) {
        let limits = Limits { blocks: 4, bytes };
        let mut translator = jit(limits);
        let (mut ram, cpu) = program(&[0x40, 0xF4]);
        ram.space = 1;
        for round in 0..rounds {
            let op = if round % 2 == 0 { 0x40 } else { 0x48 };
            ram.store(CODE, &[op]).unwrap();
            let mut got = cpu;
            let ran = translator.run(&mut got, &mut ram, None, 10).unwrap();
            prop_assert!(matches!(ran.exit, Exit::Trap(_)), "{ran:?}");
            prop_assert!(<Wasmi as Loader<u32>>::held(translator.engine()) <= bytes, "{} > {bytes}", <Wasmi as Loader<u32>>::held(translator.engine()));
        }
    }
}

/// module を読み込めない実行器。他は wasmi のまま。
struct Refusing(Wasmi);

impl sake_guestmem::region::RegionSource for Refusing {
    type Region = sake_wasmi::WasmiRegion;

    fn region(&mut self) -> sake_wasmi::WasmiRegion {
        self.0.region()
    }
}

impl Loader<u32> for Refusing {
    type Module = sake_wasmi::Block;
    type Error = sake_wasmi::Failure;

    fn instantiate(&mut self, _batch: &sake_wasm::batch::Batch) -> Result<Vec<Self::Module>, Self::Error> {
        Err(sake_wasmi::Failure::State)
    }

    fn release(&mut self, module: Self::Module) {
        <Wasmi as Loader<u32>>::release(&mut self.0, module);
    }

    fn held(&self) -> usize {
        <Wasmi as Loader<u32>>::held(&self.0)
    }

    fn link(&mut self, slot: sake_wasm::abi::Slot, start: u32, module: &Self::Module) -> Result<(), Self::Error> {
        <Wasmi as Loader<u32>>::link(&mut self.0, slot, start, module)
    }

    fn unlink(&mut self) {
        <Wasmi as Loader<u32>>::unlink(&mut self.0);
    }

    fn unlink_slot(&mut self, slot: sake_wasm::abi::Slot) {
        <Wasmi as Loader<u32>>::unlink_slot(&mut self.0, slot);
    }
}

impl Engine for Refusing {
    fn call<B: sake_guestmem::backing::Backing>(&mut self, module: &Self::Module, cpu: &mut sake_cpu::Cpu, bus: &mut B, run: sake_wasm::abi::Run, code: sake_wasm::abi::Running, chain: &sake_wasm::dispatch::Chain) -> Result<sake_wasm::dispatch::Called, Self::Error> {
        self.0.call(module, cpu, bus, run, code, chain)
    }
}

/// 実行器が失敗したら、統括はその失敗を返して止まる。最初のブロックを読み込めないなら、CPU も
/// メモリも一命令も進まない。
#[test]
fn a_failing_engine_stops_the_run_with_its_error() {
    let profile = sake_wasm::TargetProfile { translate_after: 0, ..sake_wasm::TargetProfile::BASELINE };
    let mut translator = sake_wasm::dispatch::Translator::new(Refusing(Wasmi::new().unwrap()), profile, Limits::DEFAULT);
    let (ram, cpu) = program(&[0x40, 0xF4]);
    let (mut got_cpu, mut got_ram) = (cpu, ram.clone());
    let got = translator.run(&mut got_cpu, &mut got_ram, None, 100);
    assert!(matches!(got, Err(sake_wasm::dispatch::Broken::Engine(sake_wasmi::Failure::State))), "{got:?}");
    assert_eq!(got_cpu, cpu);
    assert_eq!(got_ram, ram);
    assert_eq!(translator.blocks(), 0);
}

/// 置き場が上限に届いても、毎回使うブロック (入口から呼ぶか、つないで走る) は追い出さず、一度しか走らない
/// ブロックから追い出す (上限で全てを捨てると、よく走るブロックを毎回訳し直す)。追い出す順は実行ごとに同じ。
#[test]
fn a_full_cache_keeps_the_blocks_in_use() {
    const STUBS: u32 = 120;
    let (ram, cpu, head, budget) = super::harness::stub_loop(STUBS);
    let run = |limits: Limits| {
        let mut translator: super::harness::Jit = sake_wasm::dispatch::Translator::new(Wasmi::new().unwrap(), sake_wasm::TargetProfile { translate_after: 0, regions: sake_wasm::region::Regions::Single, ..sake_wasm::TargetProfile::OPTIMIZING }, limits);
        super::harness::same_for(&mut translator, &ram, cpu, None, budget);
        let stats = translator.stats();
        (stats.translated, stats.flushes, translator.blocks(), translator.block(head).is_some(), translator.engine().held())
    };
    // 上限の無い実行が持つ module のバイト数の 1/4 を、バイト数の上限にする。
    let whole = run(Limits { blocks: 1 << 20, bytes: 64 << 20 }).4;
    // ちょうど上限までは置ける (上限と同じバイト数では追い出さない)。
    assert_eq!(run(Limits { blocks: 1 << 20, bytes: whole }).1, 0, "上限と同じ {whole} バイトで追い出した");
    for limits in [Limits { blocks: 8, bytes: 64 << 20 }, Limits { blocks: 1 << 20, bytes: whole / 4 }] {
        let (translated, flushes, blocks, kept, held) = run(limits);
        assert!(flushes > 0, "{limits:?}: 上限に届いていない");
        assert!(blocks <= limits.blocks, "{limits:?}: ブロックが {blocks}");
        assert!(held <= limits.bytes, "{limits:?}: 実行器が {held} バイトを持つ");
        // ブロックの数の上限では、最初のブロックと、よく走る head は一度だけ訳し、新しい番地の jmp はそれぞれ
        // 一度だけ訳す。バイト数は実行器が全ての module を返すまで減らない (wasmi) ので、head も追い出しうる。
        if limits.blocks == 8 {
            assert_eq!(translated, u64::from(STUBS) + 2, "{limits:?}: head を訳し直した (追い出した数 {flushes})");
            assert!(kept, "{limits:?}: よく走る head を追い出した");
        }
        assert_eq!(run(limits), (translated, flushes, blocks, kept, held), "{limits:?}: 追い出しが実行ごとに違う");
    }
}
