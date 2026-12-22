//! 64 ビットの x86 のブロックの module を wasmi で動かし、参照実行器 (sake-x64) と照合する。

use sake_cpu::exec::BlockLimit;
use sake_guestmem::tlb::{TLB_SLOTS, WIDE_ENTRY_BYTES};
use sake_harness::x64::{CODE, Case, DATA, END, READ_ONLY, case, reference, shown};
use sake_harness::{Flat, Rng};
use sake_isa::{Addr64, Bus};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::ir::{Stop, Wide};
use sake_ssa::simplify::simplify;
use sake_ssa::x64::lift::lift;
use sake_ssa::x64::{Block, X64};
use sake_wasm::abi::{Bases, Code, Stored};
use sake_wasm::wide::head::Head;
use sake_wasm::wide::{Far, abi, answer, module, x64};
use sake_x64::exec::step;
use sake_x64::{Cpu, Reg};
use wasmi::{Caller, Engine, Linker, Memory, MemoryType, Module, Store, TypedFunc};

/// ゲストの記憶の中の、領域の先頭 (その前は速い経路の表)。
const REGION: u32 = 0x4_0000;
const _: () = assert!(TLB_SLOTS * WIDE_ENTRY_BYTES <= REGION);

/// 速い経路の表に載せるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Table {
    /// 何も載せない (全てのアクセスが import を呼ぶ)。
    Empty,
    /// 読める頁と書ける頁を載せる (命令の頁の書き込みは、書き換えを見つけるため載せない)。
    Full,
}

/// ホストの側: メモリと、import が呼ばれた回数。
struct Host {
    ram: Flat,
    /// 命令の範囲。
    code: (u64, u64),
    state: Option<Memory>,
    guest: Option<Memory>,
    calls: usize,
}

/// 生成した module と、その二つの記憶。
struct Loaded {
    store: Store<Host>,
    state: Memory,
    guest: Memory,
    run: TypedFunc<i64, i32>,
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
    let mut bytes = [0u8; 8];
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
    let mut bytes = [0u8; 8];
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

impl Loaded {
    fn new(engine: &Engine, head: &Head, block: &Block, case: &Case, table: Table) -> Loaded {
        let wasm = module::<X64>(head, block).expect("module を作れる");
        wasmparser::Validator::new().validate_all(&wasm).unwrap();
        let mut store = Store::new(engine, Host { ram: case.ram.clone(), code: (block.start, block.end), state: None, guest: None, calls: 0 });
        let state = Memory::new(&mut store, MemoryType::new(1, None)).unwrap();
        let guest = Memory::new(&mut store, MemoryType::new(8, None)).unwrap();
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
        // 何もつないでいない `chain`。
        linker.func_wrap("env", "chain", |_: Caller<'_, Host>, _: i64, _: i64| Code::Next.number()).unwrap();
        linker.func_wrap("env", "compute", |code: i32, a: i64, b: i64, c: i64| answer::<X64>(code.cast_unsigned(), a.cast_unsigned(), b.cast_unsigned(), c.cast_unsigned()).unwrap().cast_signed()).unwrap();
        let module = Module::new(engine, wasm).unwrap();
        let run = linker.instantiate_and_start(&mut store, &module).unwrap().get_typed_func(&store, "run").unwrap();
        Loaded { store, state, guest, run }
    }

    /// `cpu` から実行量 `budget` で呼び、返った理由・命令の数・状態・メモリを返す。
    fn call(&mut self, cpu: &Cpu, budget: u64) -> (Code, u64, Cpu, Flat) {
        self.state.write(&mut self.store, 0, &x64::encode(cpu, Bases { tlb: 0, region: REGION })).unwrap();
        let code = self.run.call(&mut self.store, budget.cast_signed()).unwrap();
        let code = Code::ALL.into_iter().find(|known| known.number() == code).expect("知っている理由");
        let mut bytes = [0u8; x64::STATE_LEN];
        self.state.read(&self.store, 0, &mut bytes).unwrap();
        let mut cpu = *cpu;
        let steps = x64::decode(&bytes, &mut cpu).expect("状態を読み戻せる");
        let mut ram = self.store.data().ram.clone();
        let len = ram.bytes.len();
        ram.bytes.copy_from_slice(&self.guest.data(&self.store)[region()..][..len]);
        (code, steps, cpu, ram)
    }
}

/// `block` の module を実行量 `budget` で動かし、同じ数の命令を実行した参照実行器と、返った理由・状態・メモリを比べる。返った
/// 理由と、実行した命令の数を返す。
fn compare(name: &str, loaded: &mut Loaded, block: &Block, case: &Case, budget: u64) -> (Code, u64) {
    let (code, steps, mut cpu, mut ram) = loaded.call(&case.cpu, budget);
    let count = u64::try_from(block.steps.len()).unwrap();
    assert!(steps <= budget, "{name}: 実行量 {budget} を超えて {steps} 個");
    let mut expected_ram = case.ram.clone();
    let expected = reference(&case.cpu, &mut expected_ram, usize::try_from(steps).unwrap(), (block.start, block.end));
    assert_eq!((expected.steps, expected.left), (usize::try_from(steps).unwrap(), false), "{name}: 参照が先に止まった");
    let same = |cpu: &Cpu, ram: &Flat, expected: &Cpu, expected_ram: &Flat| {
        assert!(cpu == expected && ram == expected_ram, "{name} ({code:?}, {steps} 個): 入口 {}\n参照 {}\nWasm {}\nメモリの一致 {}\n{block:#?}", shown(&case.cpu), shown(expected), shown(cpu), ram == expected_ram);
    };
    same(&cpu, &ram, &expected.cpu, &expected_ram);
    match code {
        Code::Interpret => assert!(step(&mut cpu, &mut ram).is_err(), "{name}: 完了する命令の前で止まった"),
        Code::Short => assert!(steps.is_multiple_of(count) && cpu.rip == block.start && budget.strict_sub(steps) < count, "{name}: 実行量が残っている"),
        Code::Next => assert!(expected.rewritten || steps.is_multiple_of(count), "{name}: 途中で返った"),
        Code::Budget | Code::Fault | Code::Trap => panic!("{name}: 作らない理由"),
    }
    assert!(!expected.rewritten || code == Code::Next, "{name}: 書き換えた後に {code:?}");
    (code, steps)
}

/// 種 `seed` の命令の数 (1 から 12)。
fn length(seed: u64) -> usize {
    usize::try_from(seed % 12).unwrap().strict_add(1)
}

/// 持ち上げる命令の場合。奇数の種では、最後に先頭へ戻る条件分岐を足す。
fn looped_case(seed: u64) -> Case {
    let mut case = case(seed, length(seed), |ram, rip| {
        let block = lift(ram, rip, None, BlockLimit::ONE);
        (block.steps.len() == 1).then_some(block.stop == Stop::Branch)
    });
    if seed % 2 == 1 {
        let back = 0i32.strict_sub_unsigned(u32::try_from(case.len).unwrap()).strict_sub(6);
        let condition = 0x80 | (Rng::new(seed).byte() & 0x0F);
        let [a, b, c, d] = back.to_le_bytes();
        case.ram.bytes[case.len..][..6].copy_from_slice(&[0x0F, condition, a, b, c, d]);
    }
    case
}

/// 無作為な命令の列の module は、持ち上げたままでも最適化した後でも、表が空でも載っていても、どの実行量でも、参照実行器と同じに動く。
#[test]
fn x64_modules_run_the_same_as_the_reference() {
    let (engine, head) = (Engine::default(), Head::new());
    // Next・Short・Interpret で返った数、二周以上走った数、命令の数。
    let mut tally = [0u64; 5];
    for seed in 0..1500u64 {
        let case = looped_case(seed);
        let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
        let small = simplify(&dedupe_loads(&simplify(&block)));
        let count = u64::try_from(block.steps.len()).unwrap();
        for (name, block) in [("持ち上げ", &block), ("最適化", &small)] {
            for table in [Table::Empty, Table::Full] {
                for budget in [count - 1, count, count * 3 + count / 2] {
                    let name = format!("種 {seed} ({name}, {table:?}, 実行量 {budget})");
                    let mut loaded = Loaded::new(&engine, &head, block, &case, table);
                    let (code, steps) = compare(&name, &mut loaded, block, &case, budget);
                    let at = match code {
                        Code::Next => 0,
                        Code::Short => 1,
                        Code::Interpret | Code::Budget | Code::Fault | Code::Trap => 2,
                    };
                    tally[at] += 1;
                    tally[3] += u64::from(steps > count);
                    tally[4] += steps;
                }
            }
        }
    }
    let [next, short, interpret, rounds, steps] = tally;
    assert!(next > 5000 && short > 5000 && interpret > 300 && rounds > 300 && steps > 50_000, "偏っている: {tally:?}");
}

/// 命令の列 `code` と、カウンタ RCX が `rounds` の場合。
fn program(code: &[u8], rounds: u64) -> Case {
    let mut case = case(0, 1, |_, _| Some(false));
    case.ram.bytes[..0x100].fill(0xF4);
    case.ram.bytes[..code.len()].copy_from_slice(code);
    case.cpu.set_reg(Reg::Rcx, rounds);
    case.cpu.set_reg(Reg::Rsi, DATA);
    case.len = code.len();
    case
}

/// 先頭へ戻る module は、実行量のある間、一度の呼び出しで周を続ける。フラグを読まない周も、次の周がフラグを読む周も同じ。
#[test]
fn an_x64_loop_runs_many_rounds_in_one_call() {
    let (engine, head) = (Engine::default(), Head::new());
    for (code, count) in [
        // add rax,rcx; dec rcx; jne
        (&[0x48, 0x01, 0xC8, 0x48, 0xFF, 0xC9, 0x75, 0xF8][..], 3u64),
        // adc rax,rcx; mov [rsi],rax; dec rcx; jne (CF を次の周が読む)
        (&[0x48, 0x11, 0xC8, 0x48, 0x89, 0x06, 0x48, 0xFF, 0xC9, 0x75, 0xF5], 4),
        // xchg rax,rbx; add rbx,[rsi]; sub rcx,1; jne
        (&[0x48, 0x93, 0x48, 0x03, 0x1E, 0x48, 0x83, 0xE9, 0x01, 0x75, 0xF5], 4),
    ] {
        let case = program(code, 100);
        let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
        assert_eq!(u64::try_from(block.steps.len()).unwrap(), count);
        for (budget, expected, steps) in [(1000, Code::Next, 100 * count), (50 * count, Code::Next, 50 * count), (50 * count + 1, Code::Short, 50 * count)] {
            let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Full);
            assert_eq!(compare("周", &mut loaded, &block, &case, budget), (expected, steps), "{code:x?} 実行量 {budget}");
        }
    }
}

/// 表に載った頁の中のアクセスは import を呼ばず、頁をまたぐものと、命令の頁への書き込みは呼ぶ。
#[test]
fn x64_accesses_take_the_fast_path() {
    let (engine, head) = (Engine::default(), Head::new());
    // mov rax,[rsi]; mov [rsi+8],rax; hlt
    let code = [0x48, 0x8B, 0x06, 0x48, 0x89, 0x46, 0x08];
    for (rsi, table, calls) in [(DATA, Table::Full, 0), (DATA, Table::Empty, 2), (DATA + 0xFF8, Table::Full, 0), (DATA + 0xFFC, Table::Full, 1), (DATA + 0xFF4, Table::Full, 1), (CODE + 0x100, Table::Full, 1)] {
        let mut case = program(&code, 0);
        case.cpu.set_reg(Reg::Rsi, rsi);
        let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
        let mut loaded = Loaded::new(&engine, &head, &block, &case, table);
        assert_eq!(compare("速い経路", &mut loaded, &block, &case, 2), (Code::Next, 2));
        assert_eq!(loaded.store.data().calls, calls, "{rsi:#x} {table:?}");
    }
}

/// 番号と演算は一対一で、知らない番号は拒む。
#[test]
fn far_codes_round_trip() {
    let known: Vec<Far> = [Far::MulHigh, Far::MulHighU].into_iter().chain(Wide::ALL.into_iter().map(Far::Wide)).chain((1..=24).map(Far::Flags)).collect();
    let codes: std::collections::BTreeSet<u32> = known.iter().map(|far| far.code()).collect();
    assert_eq!(codes.len(), known.len());
    for far in known {
        assert_eq!(Far::from_code(far.code()), Some(far));
        assert!(answer::<X64>(far.code(), 1, 2, 3).is_some(), "{far:?}");
    }
    for unknown in [8, 63, 64, 64 + 25, u32::MAX] {
        assert_eq!(answer::<X64>(unknown, 1, 2, 3), None, "{unknown}");
    }
}

/// 次の周の途中で失敗しても、前の周が変えた DF が、遅延した形で書くフラグの中に残る。
#[test]
fn a_fault_in_a_later_x64_round_keeps_the_flags_of_the_earlier_one() {
    let (engine, head) = (Engine::default(), Head::new());
    // adc rbx,0; cmp rax,1; mov rdx,[rsi]; add rsi,0x3000; std; dec rcx; jne
    let code = [0x48, 0x83, 0xD3, 0x00, 0x48, 0x83, 0xF8, 0x01, 0x48, 0x8B, 0x16, 0x48, 0x81, 0xC6, 0x00, 0x30, 0x00, 0x00, 0xFD, 0x48, 0xFF, 0xC9, 0x75, 0xE8];
    let case = program(&code, 100);
    let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
    let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Full);
    // 領域は 5 頁なので、三周目の読み出しが失敗する。
    assert_eq!(compare("途中の失敗", &mut loaded, &block, &case, 1000), (Code::Interpret, 2 * 7 + 2));
}

/// 割り算は、上位が 0・上位が下位の符号の広がりの形 (Wasm の一語の割り算で書く) も、他の形も、境の値で参照実行器と同じに動く。
#[test]
fn x64_divisions_match_the_reference_at_the_edges() {
    const EDGES: [u64; 9] = [0, 1, 2, 7, 0x8000_0000, 0xFFFF_FFFF, i64::MIN.cast_unsigned(), u64::MAX - 1, u64::MAX];
    let (engine, head) = (Engine::default(), Head::new());
    for before in [&[0x48, 0x99][..], &[0x31, 0xD2], &[0x99], &[0x90]] {
        for divide in [&[0x48, 0xF7, 0xF1][..], &[0x48, 0xF7, 0xF9], &[0xF7, 0xF1], &[0xF7, 0xF9]] {
            // cqo・xor edx,edx・cdq・nop の後に div・idiv
            let code = [before, divide].concat();
            let mut case = program(&code, 0);
            let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
            let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Empty);
            for (rax, rcx) in EDGES.into_iter().flat_map(|rax| EDGES.into_iter().map(move |rcx| (rax, rcx))) {
                for rdx in [0, 1, u64::MAX] {
                    for (reg, value) in [(Reg::Rax, rax), (Reg::Rcx, rcx), (Reg::Rdx, rdx)] {
                        case.cpu.set_reg(reg, value);
                    }
                    compare("割り算", &mut loaded, &block, &case, 2);
                }
            }
        }
    }
}

/// 知らない演算の番号の状態は読み戻さず、CPU の状態を変えない。
#[test]
fn an_unknown_lazy_code_changes_nothing() {
    let mut cpu = Cpu::new(CODE);
    let mut bytes = x64::encode(&cpu, Bases { tlb: 0, region: REGION });
    bytes[usize::try_from(abi::NEXT).unwrap()] = 0x55;
    bytes[usize::try_from(abi::LAZY_OP).unwrap()] = 25;
    assert_eq!(x64::decode(&bytes, &mut cpu), None);
    assert_eq!(cpu, Cpu::new(CODE));
    bytes[usize::try_from(abi::LAZY_OP).unwrap()] = 24;
    assert_eq!(x64::decode(&bytes, &mut cpu), Some(0));
    assert_eq!(cpu.rip & 0xFF, 0x55);
}
