//! Arm64 のブロックの module を wasmi で動かし、参照実行器 (sake-arm64) と照合する。

use sake_arm64::{Cpu, Gpr, Index, Reservation, Size, Span};
use sake_harness::Rng;
use sake_harness::wide::{CODE, Case, DATA, READ_ONLY};
use sake_ssa::arm64::Arm64;
use sake_ssa::simplify::simplify;
use sake_wasm::abi::Code;
use sake_wasm::wide::head::Head;
use wasmi::Engine;

use super::wide_module::{Loaded, Table, case, compare, lifted, modules_match};

mod crc;
mod uniform_shift;

/// 同じ writer の二つの生成 module を数え、必要なら実測用の成果物に残す。
fn generated_pair(head: &Head, blocks: [&sake_ssa::arm64::Block; 2], names: [String; 2]) -> [(Vec<u8>, usize); 2] {
    let directory = std::env::var_os("SAKE_CRC_MODULE_DIR").filter(|path| !path.is_empty()).map(std::path::PathBuf::from);
    if let Some(path) = &directory {
        std::fs::create_dir_all(path).unwrap();
    }
    let mut names = names.into_iter();
    blocks.map(|block| {
        let bytes = sake_wasm::wide::module::<Arm64>(head, core::slice::from_ref(block)).unwrap();
        let operators = wasmparser::Parser::new(0).parse_all(&bytes).filter_map(|item| {
            if let wasmparser::Payload::CodeSectionEntry(body) = item.unwrap() {
                Some(body.get_operators_reader().unwrap().into_iter().map(Result::unwrap).count())
            } else {
                None
            }
        }).sum();
        let name = names.next().unwrap();
        if let Some(path) = &directory {
            std::fs::write(path.join(name), &bytes).unwrap();
        }
        (bytes, operators)
    })
}

/// 一命令の新旧の形を同じ入口から作り、同じ writer で計測する。
struct ComparedModules {
    case: Case<Cpu>,
    direct: sake_ssa::arm64::Block,
    old: sake_ssa::arm64::Block,
    metrics: [(Vec<u8>, usize); 2],
}

fn compare_modules(head: &Head, word: u32, old_shape: impl FnOnce(&sake_ssa::arm64::Block) -> sake_ssa::arm64::Block, names: [String; 2]) -> ComparedModules {
    let case = program(&[word], 0);
    let entry = lifted::<Arm64>(&case);
    assert_eq!(entry.steps.len(), 1);
    let direct = simplify(&entry);
    let old = old_shape(&entry);
    let metrics = generated_pair(head, [&direct, &old], names);
    ComparedModules { case, direct, old, metrics }
}

/// 番号 `number` のレジスタ。
fn x(number: u8) -> Gpr {
    Gpr::X(Index::new(number).unwrap())
}

/// `case` の命令の列の後 (`at` 番目) に命令 `word` を置く。
fn put(case: &mut Case<Cpu>, at: usize, word: u32) {
    case.ram.bytes[at.strict_mul(4)..][..4].copy_from_slice(&word.to_le_bytes());
}

/// 持ち上げる命令の場合。奇数の種では、最後に先頭へ戻る条件分岐を足す。
fn looped_case(seed: u64) -> Case<Cpu> {
    let mut case = case::<Arm64>(seed);
    if seed % 2 == 1 {
        let back = 0u32.wrapping_sub(u32::try_from(case.len / 4).unwrap()) & 0x7_FFFF;
        let condition = u32::from(Rng::new(seed).byte() & 0x0F);
        let at = case.len / 4;
        put(&mut case, at, 0x5400_0000 | back << 5 | condition);
    }
    case
}

/// 無作為な命令の列の module は参照実行器と同じに動く。
#[test]
fn arm64_modules_run_the_same_as_the_reference() {
    modules_match::<Arm64>(looped_case);
    // add x2,x2,x1; b +4 (a standalone block, no repeated rounds).
    super::wide_module::check_standalone_budget::<Arm64>(&program(&[0x8B01_0042, 0x1400_0001], 1));
}

/// 命令 `words` の場合。X0 はデータを指し、X1 は `rounds`。
pub(super) fn program(words: &[u32], rounds: u64) -> Case<Cpu> {
    let mut case = case::<Arm64>(0);
    case.ram.bytes[..0x100].fill(0);
    for (at, word) in words.iter().enumerate() {
        put(&mut case, at, *word);
    }
    case.cpu.set(x(0), Size::X, DATA);
    case.cpu.set(x(1), Size::X, rounds);
    case.cpu.reservation = None;
    case.len = words.len().strict_mul(4);
    case
}

/// 先頭へ戻る module は、実行量のある間、一度の呼び出しで周を続ける。フラグを次の周が読んでも、排他の印を周が付けて消しても同じ。
#[test]
fn an_arm64_loop_runs_many_rounds_in_one_call() {
    let (engine, head) = (Engine::default(), Head::new());
    for (words, count) in [
        // add x2,x2,x1; subs x1,x1,#1; b.ne
        (&[0x8B01_0042, 0xF100_0421, 0x54FF_FFC1][..], 3u64),
        // adcs x2,x2,x1; str x2,[x0]; sub x1,x1,#1; cbnz x1 (C を次の周が読む)
        (&[0xBA01_0042, 0xF900_0002, 0xD100_0421, 0xB5FF_FFA1], 4),
        // ldxr x3,[x0]; add x3,x3,x1; stxr w4,x3,[x0]; subs x1,x1,#1; b.ne
        (&[0xC85F_7C03, 0x8B01_0063, 0xC804_7C03, 0xF100_0421, 0x54FF_FF81], 5),
    ] {
        let case = program(words, 100);
        let block = simplify(&lifted::<Arm64>(&case));
        assert_eq!(u64::try_from(block.steps.len()).unwrap(), count);
        for (budget, expected, steps) in [(1000, Code::Next, 100 * count), (50 * count, Code::Short, 50 * count), (50 * count + 1, Code::Short, 50 * count)] {
            let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Full);
            assert_eq!(compare("周", &mut loaded, &block, &case, budget), (expected, steps), "{words:x?} 実行量 {budget}");
        }
    }
}

/// X0 が `addr` を指す命令 `word` 一つの module を動かし、参照実行器と比べる。返った理由と、import を呼んだ数。
fn once(word: u32, addr: u64, table: Table) -> (Code, usize) {
    once_with_memory(word, addr, table, sake_wasm::wide::MemoryPath::Guarded)
}

fn once_with_memory(word: u32, addr: u64, table: Table, path: sake_wasm::wide::MemoryPath) -> (Code, usize) {
    let mut case = program(&[word], 0);
    case.cpu.set(x(0), Size::X, addr);
    let block = simplify(&lifted::<Arm64>(&case));
    let mut loaded = Loaded::with_memory(&Engine::default(), &Head::new(), &block, &case, table, path);
    let (code, _) = compare("一つの命令", &mut loaded, &block, &case, 1);
    (code, loaded.store.data().calls)
}

/// 組の書き込みは 16 バイトか 32 バイトを一度に書く: 表に載った頁の中なら import を呼ばず、頁をまたぐものは一度だけ呼び、半分だけ書けることは無い。
#[test]
fn arm64_pair_stores_are_one_access() {
    // stp x2,x3,[x0]; stp q2,q3,[x0]
    for (word, bytes) in [(0xA900_0C02, 16), (0xAD00_0C02, 32)] {
        for (addr, table, calls, code) in [
            (DATA, Table::Full, 0, Code::Next),
            (DATA + 0x1000 - bytes, Table::Full, 0, Code::Next),
            (DATA + 0x1001 - bytes, Table::Full, 1, Code::Next),
            (DATA, Table::Empty, 1, Code::Next),
            (READ_ONLY - bytes / 2, Table::Full, 1, Code::Interpret),
            (CODE + 0x100, Table::Full, 1, Code::Next),
        ] {
            assert_eq!(once(word, addr, table), (code, calls), "{word:#x} {addr:#x} {table:?}");
        }
    }
}

/// DC ZVA は、塊の中のどの番地を渡しても 64 バイトの塊を 0 にする。表に載った頁なら import を呼ばず、載っていなければ受け渡しの
/// 領域の 32 バイトで二度呼ぶ。書けない塊は参照実行器へ戻り、走っているブロックの命令を消せば命令の後で返る。
#[test]
fn arm64_zero_blocks_are_written_by_the_block() {
    // dc zva, x0
    for (addr, table, calls, code) in [
        (DATA, Table::Full, 0, Code::Next),
        (DATA + 0x7F, Table::Full, 0, Code::Next),
        (DATA + 0xFFF, Table::Full, 0, Code::Next),
        (DATA + 0x45, Table::Empty, 2, Code::Next),
        (0x5A00_0000_0000_0000 | DATA, Table::Full, 2, Code::Next),
        (READ_ONLY + 8, Table::Full, 2, Code::Interpret),
        (CODE + 0x100, Table::Full, 2, Code::Next),
        (CODE + 4, Table::Full, 2, Code::Next),
    ] {
        assert_eq!(once(0xD50B_7420, addr, table), (code, calls), "{addr:#x} {table:?}");
    }
}

/// 札 (番地の上の 8 ビット) のある番地の読み書きも、参照実行器へ戻らずに、札を除いた番地で終わる。OS の番地 (ビット 55 が 1) は完了しない。
#[test]
fn tagged_arm64_addresses_stay_in_the_block() {
    // ldr x2,[x0]; stp x2,x3,[x0]; ldr q2,[x0]; stp q2,q3,[x0]
    for word in [0xF940_0002, 0xA900_0C02, 0x3DC0_0002, 0xAD00_0C02] {
        for (tag, code) in [(0x5A << 56, Code::Next), (0xFF << 56, Code::Next), (1 << 55, Code::Interpret), (0xFF80 << 48, Code::Interpret)] {
            for table in [Table::Empty, Table::Full] {
                assert_eq!(once(word, tag | DATA, table).0, code, "{word:#x} {tag:#x} {table:?}");
            }
        }
    }
}

/// 排他の書き込みは、番地も大きさも合う印があるときだけ書き、合わなければ書けない番地でも完了する。
#[test]
fn arm64_exclusive_stores_write_only_when_held() {
    let (engine, head) = (Engine::default(), Head::new());
    // stxr w4,x3,[x0]
    let store = [0xC804_7C03];
    for (addr, held, calls, code) in [
        (DATA, Some((DATA, Span::B8)), 1, Code::Next),
        (DATA, Some((DATA, Span::B4)), 0, Code::Next),
        (DATA, Some((DATA + 8, Span::B8)), 0, Code::Next),
        (DATA, None, 0, Code::Next),
        (READ_ONLY, None, 0, Code::Next),
        (READ_ONLY, Some((READ_ONLY, Span::B8)), 1, Code::Interpret),
        (DATA + 4, Some((DATA + 4, Span::B8)), 0, Code::Interpret),
    ] {
        let mut case = program(&store, 0);
        case.cpu.set(x(0), Size::X, addr);
        case.cpu.reservation = held.map(|(addr, span)| Reservation { addr, span });
        let block = simplify(&lifted::<Arm64>(&case));
        let mut loaded = Loaded::new(&engine, &head, &block, &case, Table::Empty);
        assert_eq!(compare("排他の書き込み", &mut loaded, &block, &case, 1).0, code, "{addr:#x} {held:?}");
        assert_eq!(loaded.store.data().calls, calls, "{addr:#x} {held:?}");
    }
}

/// 割り算は、0 で割るときも最小の値を -1 で割るときも、上位の半分だけが 0 でない除数でも、参照実行器と同じ。
#[test]
fn arm64_divisions_match_the_reference_at_the_edges() {
    let (engine, head) = (Engine::default(), Head::new());
    let values = [0, 1, 7, u64::MAX, 1 << 63, 1 << 31, 1 << 32, u64::from(u32::MAX), 0xFFFF_FFFF_8000_0000];
    // udiv x2,x0,x1; sdiv x3,x0,x1; udiv w4,w0,w1; sdiv w5,w0,w1
    let mut case = program(&[0x9AC1_0802, 0x9AC1_0C03, 0x1AC1_0804, 0x1AC1_0C05], 0);
    for (dividend, divisor) in values.into_iter().flat_map(|a| values.map(|b| (a, b))) {
        case.cpu.set(x(0), Size::X, dividend);
        case.cpu.set(x(1), Size::X, divisor);
        let block = lifted::<Arm64>(&case);
        for block in [&block, &simplify(&block)] {
            let mut loaded = Loaded::new(&engine, &head, block, &case, Table::Empty);
            assert_eq!(compare("割り算", &mut loaded, block, &case, 4), (Code::Next, 4), "{dividend:#x} / {divisor:#x}");
        }
    }
}

/// CMP and B.EQ/B.NE take the same branch as the reference for sign-bit edge
/// values and use a single zero comparison in the generated Wasm.
#[test]
fn arm64_zero_equality_uses_eqz_and_matches_the_reference() {
    for word in [0x5400_0040, 0x5400_0041] { // b.eq/b.ne +8
        for value in [0, 1, 0x8000_0000_0000_0000, u64::MAX] {
            let case = program(&[0xF100_003F, word], value); // cmp x1,#0
            super::wide_module::check_zero_comparison::<Arm64>(&case, 2);
        }
    }
}

/// 組の書き込みと 64 バイトの 0 書き、札のある番地も同じ import で終わる。
#[test]
fn arm64_import_only_accesses_match_the_empty_table() {
    for word in [0xF940_0002, 0xA900_0C02, 0x3DC0_0002, 0xAD00_0C02, 0xD50B_7420] {
        for addr in [DATA, DATA + 0xFFF, READ_ONLY - 8, READ_ONLY + 8, CODE + 4, 0x5A00_0000_0000_0000 | DATA, (1 << 55) | DATA] {
            let expected = once(word, addr, Table::Empty);
            assert_eq!(once_with_memory(word, addr, Table::Empty, sake_wasm::wide::MemoryPath::ImportOnly), expected, "{word:#x} {addr:#x}");
        }
    }
}

mod pmull;


/// 実際の SBFM 別名と拡張オペランドは、どちらも幅に応じた符号拡張一命令で参照実行器と一致する。
#[test]
fn arm64_sign_extensions_use_one_operator_and_match_the_reference() {
    for (words, expected) in [
        ([0x9340_1C22, 0x8B21_8002], [1, 0, 0, 0, 0, 0]), // sxtb x2,w1; add x2,x0,w1,sxtb
        ([0x9340_3C22, 0x8B21_A002], [0, 1, 0, 0, 0, 0]), // sxth x2,w1; add x2,x0,w1,sxth
        ([0x9340_7C22, 0x8B21_C002], [0, 0, 1, 0, 0, 0]), // sxtw x2,w1; add x2,x0,w1,sxtw
    ] {
        for word in words {
            // b +4 terminates the lifted block without returning to its entry.
            let mut case = program(&[word, 0x1400_0001], 0);
            super::wide_module::check_sign_extension::<Arm64>(&mut case, expected, |cpu, value| cpu.set(x(1), Size::X, value));
        }
    }
}
