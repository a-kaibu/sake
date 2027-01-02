//! 64 ビットの CPU のブロックの module を wasmi で動かし、参照実行器と照合する道具。

use sake_cpu::exec::BlockLimit;
use sake_guestmem::tlb::{TLB_SLOTS, WIDE_ENTRY_BYTES};
use sake_harness::Flat;
use sake_harness::wide::{CODE, Case, DATA, END, Guest, READ_ONLY, reference};
use sake_isa::{Addr64, Bus};
use sake_ssa::Rounding;
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::{Block, Stop};
use sake_ssa::simplify::simplify;
use sake_wasm::abi::{Bases, Code, Stored};
use sake_wasm::wide::dispatch::Arch;
use sake_wasm::wide::head::Head;
use sake_wasm::wide::{MemoryPath, abi, answer, module, module_with_memory};
use wasmi::{Caller, Engine, Linker, Memory, MemoryType, Module, Store, TypedFunc};

mod inverted_comparison;
mod rotation;

/// ゲストの記憶の中の、領域の先頭 (その前は速い経路の表)。
pub(super) const REGION: u32 = 0x8_0000;
const _: () = assert!(TLB_SLOTS * WIDE_ENTRY_BYTES <= REGION);

/// 速い経路の表に載せるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Table {
    /// 何も載せない (全てのアクセスが import を呼ぶ)。
    Empty,
    /// 読める頁と書ける頁を載せる (命令の頁の書き込みは、書き換えを見つけるため載せない)。
    Full,
}

/// ホストの側: メモリと、import が呼ばれた回数。
pub(super) struct Host {
    ram: Flat,
    /// 命令の範囲。
    code: (u64, u64),
    state: Option<Memory>,
    guest: Option<Memory>,
    pub(super) calls: usize,
}

/// 生成した module と、その二つの記憶。
pub(super) struct Loaded<I> {
    pub(super) store: Store<Host>,
    state: Memory,
    guest: Memory,
    run: TypedFunc<i64, i32>,
    isa: core::marker::PhantomData<fn() -> I>,
}

/// ゲストの記憶の領域を `ram` に写し、または `ram` から写す位置。
fn region() -> usize {
    usize::try_from(REGION).unwrap()
}

/// 読み出しの import: `ram` を領域と同じにしてから読み、受け渡しの領域へ置く。失敗なら 0 でない値。
fn read(mut cx: Caller<'_, Host>, addr: i64, size: i32) -> i32 {
    let (state, guest) = (cx.data().state.unwrap(), cx.data().guest.unwrap());
    let (memory, host) = guest.data_and_store_mut(&mut cx);
    host.calls = host.calls.strict_add(1);
    let len = host.ram.bytes.len();
    host.ram.bytes.copy_from_slice(&memory[region()..][..len]);
    let mut bytes = [0u8; 32];
    let size = usize::try_from(size).unwrap();
    if host.ram.load(Addr64::new(addr.cast_unsigned()), &mut bytes[..size]).is_err() {
        return 1;
    }
    state.write(&mut cx, usize::try_from(abi::SCRATCH).unwrap(), &bytes[..size]).unwrap();
    0
}

/// 書き込みの import。
fn write(mut cx: Caller<'_, Host>, addr: i64, size: i32) -> i32 {
    let (state, guest) = (cx.data().state.unwrap(), cx.data().guest.unwrap());
    let mut bytes = [0u8; 32];
    let size = usize::try_from(size).unwrap();
    state.read(&cx, usize::try_from(abi::SCRATCH).unwrap(), &mut bytes[..size]).unwrap();
    let (memory, host) = guest.data_and_store_mut(&mut cx);
    host.calls = host.calls.strict_add(1);
    let region = &mut memory[region()..][..host.ram.bytes.len()];
    host.ram.bytes.copy_from_slice(region);
    let addr = addr.cast_unsigned();
    if host.ram.store(Addr64::new(addr), &bytes[..size]).is_err() {
        return Stored::Fault.number();
    }
    region.copy_from_slice(&host.ram.bytes);
    let end = addr.strict_add(u64::try_from(size).unwrap());
    if addr < host.code.1 && host.code.0 < end { Stored::Code.number() } else { Stored::Done.number() }
}

impl<I: Arch<Word = u64, Cpu: Guest>> Loaded<I> {
    pub(super) fn new(engine: &Engine, head: &Head, block: &Block<I>, case: &Case<I::Cpu>, table: Table) -> Loaded<I> {
        Self::with_memory(engine, head, block, case, table, MemoryPath::Guarded)
    }

    pub(super) fn with_memory(engine: &Engine, head: &Head, block: &Block<I>, case: &Case<I::Cpu>, table: Table, path: MemoryPath) -> Loaded<I> {
        let wasm = module_with_memory::<I>(head, core::slice::from_ref(block), path).expect("module を作れる");
        wasmparser::Validator::new().validate_all(&wasm).unwrap();
        let mut store = Store::new(engine, Host { ram: case.ram.clone(), code: (block.start, block.end), state: None, guest: None, calls: 0 });
        let state = Memory::new(&mut store, MemoryType::new(sake_wasm::abi::STATE_PAGES, None)).unwrap();
        let guest = Memory::new(&mut store, MemoryType::new(REGION / 0x1_0000 + 4, None)).unwrap();
        (store.data_mut().state, store.data_mut().guest) = (Some(state), Some(guest));
        let memory = guest.data_mut(&mut store);
        memory[region()..][..case.ram.bytes.len()].copy_from_slice(&case.ram.bytes);
        // 載っていない頁の印はどの頁とも等しくない 1。
        for entry in memory[..region()].chunks_exact_mut(usize::try_from(WIDE_ENTRY_BYTES).unwrap()) {
            entry[..8].copy_from_slice(&1u64.to_le_bytes());
            entry[8..16].copy_from_slice(&1u64.to_le_bytes());
        }
        if table == Table::Full {
            for page in (CODE..END).step_by(0x1000) {
                let slot = (page >> 12) & u64::from(TLB_SLOTS - 1);
                let entry = &mut memory[usize::try_from(slot.strict_mul(u64::from(WIDE_ENTRY_BYTES))).unwrap()..];
                entry[..8].copy_from_slice(&page.to_le_bytes());
                if (DATA..READ_ONLY).contains(&page) {
                    entry[8..16].copy_from_slice(&page.to_le_bytes());
                }
                entry[16..24].copy_from_slice(&0u64.wrapping_sub(CODE).to_le_bytes());
            }
        }
        let mut linker = Linker::new(engine);
        linker.define("env", "state", state).unwrap();
        linker.define("env", "guest", guest).unwrap();
        linker.func_wrap("env", "load", read).unwrap();
        linker.func_wrap("env", "store", write).unwrap();
        // 何もつないでいないつなぎの表 (どの欄も、置いていない欄と同じく Next を返すだけの関数)。
        let miss = wasmi::Func::wrap(&mut store, |_: i64| -> i32 { Code::Next.number() });
        let slots = sake_wasm::abi::LINK_SLOTS;
        linker.define("env", "links", wasmi::Table::new(&mut store, wasmi::TableType::new(wasmi::RefType::Func, slots, Some(slots)), wasmi::Ref::Func(wasmi::Nullable::Val(miss))).unwrap()).unwrap();
        linker.func_wrap("env", "compute", |code: i32, a: i64, b: i64, c: i64| answer::<I>(code.cast_unsigned(), [a, b, c].map(i64::cast_unsigned)).unwrap().cast_signed()).unwrap();
        let module = Module::new(engine, wasm).unwrap();
        let run = linker.instantiate_and_start(&mut store, &module).unwrap().get_typed_func(&store, "run").unwrap();
        Loaded { store, state, guest, run, isa: core::marker::PhantomData }
    }

    /// `cpu` から実行量 `budget` で呼び、返った理由・命令の数・状態・メモリを返す。
    pub(super) fn call(&mut self, cpu: &I::Cpu, budget: u64) -> (Code, u64, I::Cpu, Flat) {
        self.state.write(&mut self.store, 0, I::encode(cpu, Bases { tlb: 0, region: REGION }).as_ref()).unwrap();
        let code = self.run.call(&mut self.store, budget.cast_signed()).unwrap();
        let code = Code::ALL.into_iter().find(|known| known.number() == code).expect("知っている理由");
        let mut bytes = I::BLANK;
        self.state.read(&self.store, 0, bytes.as_mut()).unwrap();
        let mut cpu = *cpu;
        let steps = I::decode_state(&bytes, &mut cpu).expect("状態を読み戻せる");
        let mut ram = self.store.data().ram.clone();
        let len = ram.bytes.len();
        ram.bytes.copy_from_slice(&self.guest.data(&self.store)[region()..][..len]);
        (code, steps, cpu, ram)
    }
}

/// `block` の module を実行量 `budget` で動かし、同じ数の命令を実行した参照実行器と、返った理由・状態・メモリを比べる。返った
/// 理由と、実行した命令の数を返す。
pub(super) fn compare<I: Arch<Word = u64, Cpu: Guest>>(name: &str, loaded: &mut Loaded<I>, block: &Block<I>, case: &Case<I::Cpu>, budget: u64) -> (Code, u64) {
    let (code, steps, cpu, ram) = loaded.call(&case.cpu, budget);
    let count = u64::try_from(block.steps.len()).unwrap();
    assert!(steps <= budget, "{name}: 実行量 {budget} を超えて {steps} 個");
    let mut expected_ram = case.ram.clone();
    let expected = reference(&case.cpu, &mut expected_ram, usize::try_from(steps).unwrap(), (block.start, block.end));
    assert_eq!((expected.steps, expected.left), (usize::try_from(steps).unwrap(), false), "{name}: 参照が先に止まった");
    let same = |cpu: &I::Cpu, ram: &Flat, expected: &I::Cpu, expected_ram: &Flat| {
        assert!(cpu == expected && ram == expected_ram, "{name} ({code:?}, {steps} 個): 入口 {}\n参照 {}\nWasm {}\nメモリの一致 {}\n{block:#?}", case.cpu.shown(), expected.shown(), cpu.shown(), ram == expected_ram);
    };
    same(&cpu, &ram, &expected.cpu, &expected_ram);
    match code {
        Code::Interpret => assert!(cpu.declines(&mut ram.clone()) || !{ cpu }.step(&mut ram.clone()), "{name}: 完了する命令の前で止まった"),
        Code::Short => assert!(steps.is_multiple_of(count) && cpu.pc() == block.start && budget.strict_sub(steps) < count, "{name}: 実行量が残っている"),
        Code::Next => assert!(expected.rewritten || steps.is_multiple_of(count), "{name}: 途中で返った"),
        Code::Budget | Code::Fault | Code::Trap => panic!("{name}: 作らない理由"),
    }
    assert!(!expected.rewritten || code == Code::Next, "{name}: 書き換えた後に {code:?}");
    (code, steps)
}

/// 種 `seed` の命令の数 (1 から 12)。
pub(super) fn length(seed: u64) -> usize {
    usize::try_from(seed % 12).unwrap().strict_add(1)
}

/// 種 `seed` から、持ち上げる命令の場合を作る。
pub(super) fn case<I: Arch<Word = u64, Cpu: Guest>>(seed: u64) -> Case<I::Cpu> {
    sake_harness::wide::case(seed, length(seed), |ram, pc| {
        let block = I::lift(ram, Addr64::new(pc), None, BlockLimit::ONE, Rounding::Rounded);
        (block.steps.len() == 1).then_some(block.stop == Stop::Branch)
    })
}

/// 場合 `case` の先頭からのブロック。
pub(super) fn lifted<I: Arch<Word = u64, Cpu: Guest>>(case: &Case<I::Cpu>) -> Block<I> {
    I::lift(&mut case.ram.clone(), Addr64::new(CODE), None, BlockLimit::MAX, Rounding::Rounded)
}

/// 単独の二命令を、実行量不足と完了の両方で参照実行器と照合する。
pub(super) fn check_standalone_budget<I: Arch<Word = u64, Cpu: Guest>>(case: &Case<I::Cpu>) {
    let block = simplify(&lifted::<I>(case));
    assert_eq!(block.steps.len(), 2);
    let (engine, head) = (Engine::default(), Head::new());
    for (budget, expected, steps) in [(1, Code::Short, 0), (2, Code::Next, 2)] {
        let mut loaded = Loaded::new(&engine, &head, &block, case, Table::Full);
        assert_eq!(compare("単独", &mut loaded, &block, case, budget), (expected, steps));
    }
}

/// 1500 個の種の場合 `case` の module が、持ち上げたままでも最適化した後でも、表が空でも載っていても、どの実行量でも、参照実行器と
/// 同じに動く。
pub(super) fn modules_match<I: Arch<Word = u64, Cpu: Guest>>(case: impl Fn(u64) -> Case<I::Cpu>) {
    let (engine, head) = (Engine::default(), Head::new());
    // Next・Short・Interpret で返った数、二周以上走った数、命令の数。
    let mut tally = [0u64; 5];
    for seed in 0..1500u64 {
        let case = case(seed);
        let block = lifted::<I>(&case);
        let small = simplify(&dedupe_loads(&simplify(&block)));
        let count = u64::try_from(block.steps.len()).unwrap();
        for (name, block) in [("持ち上げ", &block), ("最適化", &small)] {
            for table in [Table::Empty, Table::Full] {
                for budget in [count.strict_sub(1), count, count.strict_mul(7).strict_div(2)] {
                    let name = format!("種 {seed} ({name}, {table:?}, 実行量 {budget})");
                    let mut loaded = Loaded::new(&engine, &head, block, &case, table);
                    let (code, steps) = compare(&name, &mut loaded, block, &case, budget);
                    let at = match code {
                        Code::Next => 0,
                        Code::Short => 1,
                        Code::Interpret | Code::Budget | Code::Fault | Code::Trap => 2,
                    };
                    tally[at] = tally[at].strict_add(1);
                    tally[3] = tally[3].strict_add(u64::from(steps > count));
                    tally[4] = tally[4].strict_add(steps);
                }
            }
        }
    }
    let [next, short, interpret, rounds, steps] = tally;
    assert!(next > 5000 && short > 5000 && interpret > 300 && rounds > 300 && steps > 50_000, "偏っている: {tally:?}");
}


/// Zero comparison in a wide module, including its actual guest effect.
pub(super) fn check_zero_comparison<I: Arch<Word = u64, Cpu: Guest>>(case: &Case<I::Cpu>, expected_steps: u64) {
    let block = simplify(&lifted::<I>(case));
    let (engine, head) = (Engine::default(), Head::new());
    assert_eq!(u64::try_from(block.steps.len()).unwrap(), expected_steps);
    let wasm = module::<I>(&head, core::slice::from_ref(&block)).unwrap();
    super::harness::assert_eqz(&wasm, true);
    let mut loaded = Loaded::new(&engine, &head, &block, case, Table::Full);
    assert_eq!(compare("zero equality", &mut loaded, &block, case, 8), (Code::Next, expected_steps));
}


/// The actual wide module uses one sign-extension operator in place of
/// two literal shifts. The other shift forms must keep their own operators.
pub(super) fn sign_operators<I: Arch<Word = u64>>(block: &Block<I>, head: &Head) -> [usize; 6] {
    use wasmparser::Operator;
    let wasm = sake_wasm::wide::module::<I>(head, core::slice::from_ref(block)).unwrap();
    wasmparser::Validator::new().validate_all(&wasm).unwrap();
    let mut counts = [0usize; 6];
    for body in super::harness::run_bodies(&wasm) {
        let mut reader = body.get_operators_reader().unwrap();
        while !reader.eof() {
            let op = reader.read().unwrap();
            for (index, found) in [
                matches!(&op, Operator::I64Extend8S), matches!(&op, Operator::I64Extend16S),
                matches!(&op, Operator::I64Extend32S), matches!(&op, Operator::I64Shl),
                matches!(&op, Operator::I64ShrS), matches!(&op, Operator::I64ShrU),
            ].into_iter().enumerate() {
                if found { counts[index] = counts[index].strict_add(1); }
            }
        }
    }
    counts
}

/// 符号境界で生成した命令と参照実行を照合する。最適化の前後で、実行量の境も確かめる。
pub(super) fn check_sign_extension<I: Arch<Word = u64, Cpu: Guest>>(case: &mut Case<I::Cpu>, expected: [usize; 6], set: impl Fn(&mut I::Cpu, u64)) {
    let (engine, head) = (Engine::default(), Head::new());
    let raw = lifted::<I>(case);
    assert_eq!(raw.steps.len(), 2);
    for block in [&raw, &simplify(&raw)] {
        assert_eq!(sign_operators(block, &head), expected);
        let mut loaded = Loaded::new(&engine, &head, block, case, Table::Empty);
        for value in [
            0, 1, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000, 0xFFFF, 0x1_0000,
            0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x1_0000_0000,
            0xABCD_EF12_8000_8080, 0xABCD_EF12_7FFF_7F7F, u64::MAX,
        ] {
            set(&mut case.cpu, value);
            assert_eq!(compare("符号拡張", &mut loaded, block, case, 1), (Code::Short, 0));
            assert_eq!(compare("符号拡張", &mut loaded, block, case, 2), (Code::Next, 2));
        }
    }
}
