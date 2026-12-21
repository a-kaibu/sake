//! まとめた module ([`sake_wasm::batch`]): 一つだけなら元の module と同じ、まとめた関数はどれも一つだけの module と
//! 同じに走る、頭の違うブロックはまとめない。製品の形では、もうすぐ翻訳する冷たい入口を一つの module にまとめて
//! 読み込み、まとめても参照実行器と等しい。

use sake_cpu::Reg;
use sake_cpu::exec::{Bus, Exit, run};
use sake_wasm::TargetProfile;
use sake_wasm::abi::{Code, Run, Running, Span, Sync, Watch};
use sake_wasm::batch::{Batch, export_name};
use sake_wasm::compiler::Compiler;
use sake_wasm::dispatch::{BATCH_MOST, Chain, Engine, Limits, Translator};
use sake_wasmi::Wasmi;

use super::harness::{CODE, DATA, case, program};

/// 長さの違う三つのブロック (どれも `[ebp+4]` を読み、`[ebp+8]` へ書く)。
const BLOCKS: [&[u8]; 3] = [
    &[0x8B, 0x45, 4, 0x89, 0x45, 8, 0xEB, 0],
    &[0xB8, 1, 0, 0, 0, 0x03, 0x45, 4, 0x89, 0x45, 8, 0xEB, 0],
    &[0x8B, 0x4D, 4, 0x01, 0xC8, 0x41, 0x89, 0x4D, 8, 0xEB, 0],
];

#[test]
fn a_batch_exports_each_block_under_its_own_name() {
    assert_eq!(export_name(0), "run");
    let names: std::collections::BTreeSet<String> = (0..1000).map(export_name).collect();
    assert_eq!(names.len(), 1000);
}

#[test]
fn one_block_batches_to_its_own_module() {
    for bytes in BLOCKS {
        let block = Compiler::default().compile(CODE, bytes, None).unwrap().block;
        let batch = Batch::of(&[&block.wasm]).unwrap();
        assert_eq!((batch.bytes(), batch.count()), (block.wasm.as_slice(), 1));
    }
    assert_eq!(Batch::of(&[]), None);
    assert_eq!(Batch::of(&[b"\0asm\x01\0\0\0"]), None);
    let block = Compiler::default().compile(CODE, BLOCKS[0], None).unwrap().block;
    // 途中で切れた module、後ろに余分なバイトのある module はまとめない。
    for cut in 0..block.wasm.len() {
        assert_eq!(Batch::of(&[&block.wasm[..cut]]), None, "{cut}");
    }
    let mut longer = block.wasm.clone();
    longer.push(0);
    assert_eq!(Batch::of(&[&longer]), None);
}

#[test]
fn blocks_with_other_heads_do_not_batch() {
    let optimized = Compiler::default().compile(CODE, BLOCKS[0], None).unwrap().block;
    let (mut ram, _) = program(BLOCKS[0]);
    let baseline = sake_wasm::translate::translate(&mut ram, CODE, None, TargetProfile::BASELINE, &sake_wasm::head::Head::new(sake_wasm::head::Imports::All)).unwrap();
    assert_eq!(Batch::of(&[&optimized.wasm, &baseline.wasm]), None);
    assert!(Batch::of(&[&baseline.wasm, &baseline.wasm]).is_some());
}

#[test]
fn a_batch_runs_each_block_like_its_own_module() {
    let blocks: Vec<_> = BLOCKS.iter().map(|bytes| Compiler::default().compile(CODE, bytes, None).unwrap().block).collect();
    let wasm: Vec<&[u8]> = blocks.iter().map(|block| block.wasm.as_slice()).collect();
    let batch = Batch::of(&wasm).unwrap();
    assert_eq!(batch.count(), BLOCKS.len());
    wasmparser::Validator::new().validate_all(batch.bytes()).unwrap();
    assert!(batch.bytes().len() < wasm.iter().map(|bytes| bytes.len()).sum::<usize>());
    let mut engine = Wasmi::new().unwrap();
    let modules = engine.instantiate(&batch).unwrap();
    assert_eq!(engine.held(), batch.bytes().len());
    assert_eq!(modules.len(), BLOCKS.len());
    for ((bytes, block), module) in BLOCKS.iter().zip(&blocks).zip(&modules) {
        let (mut ram, mut cpu) = program(bytes);
        ram.store(DATA + 4, &7u32.to_le_bytes()).unwrap();
        let watch = Watch::new(&[(sake_guestmem::Page::of(CODE), ram.generation_of(CODE))]).unwrap();
        let code = Running { span: Span { start: CODE, bytes: block.bytes }, watch };
        let budget = u64::try_from(block.insts).unwrap();
        for base in [DATA, 0] {
            cpu.set_reg(Reg::Ebp, base);
            let (mut expected, mut memory) = (cpu, ram.clone());
            let reference = run(&mut expected, &mut memory, None, budget);
            let (mut got, mut actual) = (cpu, ram.clone());
            let called = engine.call(module, &mut got, &mut actual, Run { budget, sync: Sync::INTEGER }, code, &Chain::default()).unwrap();
            assert_eq!(called.steps, reference.steps, "{bytes:02x?}");
            assert_eq!(got, expected, "{bytes:02x?}");
            assert_eq!(actual, memory, "{bytes:02x?}");
            if let Exit::Fault(fault) = reference.exit {
                assert_eq!((called.code, called.fault), (Code::Fault.number(), Some(fault)));
            }
        }
    }
    for module in modules {
        engine.release(module);
    }
}

/// 読み込んだ回数と、読み込んだ関数の数を数える実行器。他は wasmi のまま。
struct Counting(Wasmi, Loads);

/// 読み込んだ回数と、読み込んだ関数の数。
#[derive(Default)]
struct Loads {
    loads: usize,
    functions: usize,
    /// 一度に読み込んだ関数の数の最大。
    largest: usize,
}

impl sake_guestmem::region::RegionSource for Counting {
    type Region = sake_wasmi::WasmiRegion;

    fn region(&mut self) -> sake_wasmi::WasmiRegion {
        self.0.region()
    }
}

impl Engine for Counting {
    type Module = sake_wasmi::Block;
    type Error = sake_wasmi::Failure;

    fn instantiate(&mut self, batch: &Batch) -> Result<Vec<Self::Module>, Self::Error> {
        self.1.loads = self.1.loads.wrapping_add(1);
        self.1.functions = self.1.functions.wrapping_add(batch.count());
        self.1.largest = self.1.largest.max(batch.count());
        self.0.instantiate(batch)
    }

    fn call<B: sake_guestmem::backing::Backing>(&mut self, module: &Self::Module, cpu: &mut sake_cpu::Cpu, bus: &mut B, run: Run, code: Running, chain: &Chain) -> Result<sake_wasm::dispatch::Called, Self::Error> {
        self.0.call(module, cpu, bus, run, code, chain)
    }

    fn link(&mut self, slot: sake_wasm::abi::Slot, start: u32, module: &Self::Module) -> Result<(), Self::Error> {
        self.0.link(slot, start, module)
    }

    fn unlink(&mut self) {
        self.0.unlink();
    }

    fn release(&mut self, module: Self::Module) {
        self.0.release(module);
    }

    fn held(&self) -> usize {
        self.0.held()
    }
}

/// 製品の形 ([`TargetProfile::OPTIMIZING`]) で、一周に二つの入口を通るループ:
/// `mov ecx, 20; head: inc eax; jmp mid; mid: dec ecx; jnz head; hlt`。ループの頭が translate_after 回に
/// 届いたとき、mid は一つ少なく (batch_after 回以上) 入っている。二つを一度の読み込み (一つの module) で翻訳し、
/// 参照実行器と等しく走る。
#[test]
fn warm_entries_are_loaded_in_one_module() {
    let profile = TargetProfile::OPTIMIZING;
    assert!(profile.batch_after < profile.translate_after, "{profile:?}");
    let code = [0xB9, 20, 0, 0, 0, 0x40, 0xEB, 0x00, 0x49, 0x75, 0xFA, 0xF4];
    let (ram, cpu) = program(&code);
    let engine = Counting(Wasmi::new().unwrap(), Loads::default());
    let mut translator = Translator::new(engine, profile, Limits::DEFAULT);
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = run(&mut expected_cpu, &mut expected_ram, None, 1000);
    let (mut got_cpu, mut got_ram) = (cpu, ram.clone());
    let got = translator.run(&mut got_cpu, &mut got_ram, None, 1000).unwrap();
    assert_eq!((got, got_cpu), (expected, expected_cpu));
    assert_eq!(got_ram, expected_ram);
    let stats = translator.stats();
    let engine = &translator.engine().1;
    assert_eq!((stats.translated, engine.functions, engine.loads), (2, 2, 1), "{stats:?}");
}

/// 冷たい入口を一度でも数えたらまとめる形で、無作為なプログラム (自分を書き換えるものも) を何度も走らせても、
/// どの回も参照実行器と等しい。二つ以上の関数をまとめた読み込みも実際に起きる。
#[test]
fn random_programs_run_the_same_when_batched() {
    let profile = TargetProfile { translate_after: 2, batch_after: 1, ..TargetProfile::OPTIMIZING };
    let (mut loads, mut functions) = (0usize, 0usize);
    for seed in 0..600u64 {
        let rewrite = seed % 3 == 0;
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        let engine = Counting(Wasmi::new().unwrap(), Loads::default());
        let mut translator = Translator::new(engine, profile, Limits::DEFAULT);
        for _ in 0..5 {
            let case = case(seed, count, rewrite);
            let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
            let expected = run(&mut cpu, &mut ram, case.gate, case.budget);
            let (mut got_cpu, mut got_ram) = (case.cpu, case.ram);
            let got = translator.run(&mut got_cpu, &mut got_ram, case.gate, case.budget).unwrap();
            assert_eq!((got, got_cpu), (expected, cpu), "種 {seed}");
            assert_eq!(got_ram, ram, "種 {seed}");
        }
        loads = loads.wrapping_add(translator.engine().1.loads);
        functions = functions.wrapping_add(translator.engine().1.functions);
    }
    assert!(functions > loads.saturating_add(50), "読み込み {loads}、関数 {functions}");
}

/// 一周に 21 個の入口を通るループ (`mov ecx, 20; head: inc eax; jmp b1; b1: inc eax; jmp b2; … b20: dec ecx; jnz head; hlt`)。
/// ループの頭が translate_after 回に届いたとき、残りの 20 個はどれも warm だが、一つの module にまとめるのは
/// BATCH_MOST 個まで。残りは次に届いた入口と一緒に読み込む。
#[test]
fn a_batch_holds_at_most_batch_most_blocks() {
    const STEPS: u8 = 20;
    let mut code = vec![0xB9, 20, 0, 0, 0];
    for _ in 0..STEPS {
        code.extend([0x40, 0xEB, 0x00]);
    }
    let back = 5i32 - i32::try_from(code.len()).unwrap() - 2;
    code.extend([0x49, 0x75, i8::try_from(back).unwrap().to_le_bytes()[0], 0xF4]);
    let (ram, cpu) = program(&code);
    let mut translator = Translator::new(Counting(Wasmi::new().unwrap(), Loads::default()), TargetProfile::OPTIMIZING, Limits::DEFAULT);
    let (mut expected_cpu, mut expected_ram) = (cpu, ram.clone());
    let expected = run(&mut expected_cpu, &mut expected_ram, None, 10_000);
    let (mut got_cpu, mut got_ram) = (cpu, ram.clone());
    let got = translator.run(&mut got_cpu, &mut got_ram, None, 10_000).unwrap();
    assert_eq!((got, got_cpu), (expected, expected_cpu));
    assert_eq!(got_ram, expected_ram);
    let stats = translator.stats();
    let loads = &translator.engine().1;
    assert_eq!((stats.translated, loads.functions, loads.largest, loads.loads), (u64::from(STEPS) + 1, usize::from(STEPS) + 1, BATCH_MOST, 2), "{stats:?}");
}

/// 型 `types`・import `imports`・関数 `functions`・export `exports` の section を持ち、本体が空の関数一つの code を持つ module。
fn sections(types: &[u8], imports: &[u8], functions: &[u8], exports: &[u8]) -> Vec<u8> {
    let mut module = b"\0asm\x01\0\0\0".to_vec();
    for (id, body) in [(1u8, types), (2, imports), (3, functions), (7, exports), (10, &[1, 2, 0, 0x0B])] {
        module.push(id);
        module.push(u8::try_from(body.len()).unwrap());
        module.extend_from_slice(body);
    }
    module
}

/// 型 `types`・import `imports`・関数の型 `ty`・関数の番号 `run` を持つ、本体が空のブロックの形の module。
fn shaped(types: &[u8], imports: &[u8], ty: u8, run: u8) -> Vec<u8> {
    sections(types, imports, &[1, ty], &[1, 3, b'r', b'u', b'n', 0, run])
}

#[test]
fn modules_with_extra_bytes_or_other_exports_do_not_batch() {
    let types = [1, 0x60, 0, 0];
    assert!(Batch::of(&[&sections(&types, &[0], &[1, 0], &[1, 3, b'r', b'u', b'n', 0, 0])]).is_some());
    for broken in [
        sections(&types, &[0], &[1, 0, 0], &[1, 3, b'r', b'u', b'n', 0, 0]),
        sections(&types, &[0], &[1, 0], &[1, 3, b'r', b'u', b'n', 0, 0, 0]),
        sections(&types, &[0], &[1, 0], &[1, 3, b'r', b'u', b'n', 1, 0]),
    ] {
        assert_eq!(Batch::of(&[&broken]), None);
    }
}

#[test]
fn every_part_of_the_head_must_match_to_batch() {
    let base = shaped(&[1, 0x60, 0, 0], &[0], 0, 0);
    assert_eq!(Batch::of(&[&base, &base]).map(|batch| batch.count()), Some(2));
    let others = [
        shaped(&[1, 0x60, 1, 0x7F, 0], &[0], 0, 0),
        shaped(&[1, 0x60, 0, 0], &[1, 1, b'e', 1, b'f', 0, 0], 0, 0),
        shaped(&[1, 0x60, 0, 0], &[0], 1, 0),
        shaped(&[1, 0x60, 0, 0], &[0], 0, 1),
    ];
    for other in &others {
        assert!(Batch::of(&[other.as_slice()]).is_some());
        assert_eq!(Batch::of(&[&base, other]), None);
    }
}
