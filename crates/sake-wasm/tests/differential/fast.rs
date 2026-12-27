//! 速い経路の差分試験: ゲストのメモリを実行器の領域 (wasmi の `env.guest`) に置き、表 (kome の
//! `SoftTlb` と同じ約束の試験の表) を持つメモリで、baseline と最適化の段のブロックが参照実行器と
//! 等しいことを確かめる。ブロックは表で当たったアクセスを領域へ直に読み書きするので、当たりが
//! 起きていること (遅い経路へ来たアクセスが参照実行器のアクセスより十分に少ないこと) も確かめる。
//!
//! 表の約束 (kome の `SoftTlb::fill`・`protect_code` と同じ):
//!
//! - 読み出しで外れたら、読み出しの側だけを載せる (書き込みの側は空のまま)。
//! - 書き込みで外れたら、書ける頁なら両方の側を載せる。
//! - 翻訳したコードの頁 ([`Backing::protect_code`]) は、どの別名からも書き込みの側を載せない。


use proptest::prelude::*;
use sake_cpu::exec::run;
use sake_cpu::Cpu;
use sake_wasm::dispatch::Limits;
use sake_guestmem::PAGE_BITS;
use sake_guestmem::region::RegionSource;

use super::harness::{CODE, Case, DATA, Jit, case, eager};

mod ram;
use self::ram::{FastRam, Kept};
mod programs;
use self::programs::TIERS;

/// 試験のメモリの終わり。
const END: u32 = sake_harness::END;

/// `addr` から `len` バイトが触れる頁。
fn pages(addr: u32, len: usize) -> impl Iterator<Item = u32> {
    let last = u64::from(addr).checked_add(u64::try_from(len.max(1)).unwrap()).unwrap().checked_sub(1).unwrap();
    let last = u32::try_from((last >> PAGE_BITS).min(u64::from(u32::MAX >> PAGE_BITS))).unwrap();
    (addr >> PAGE_BITS)..=last
}

/// 参照実行器と、速い経路の表を持つメモリの上の統括で `case` を実行して比べる。`space` は
/// メモリの識別、`kept` は同じ識別の前の場合から持ち越した表と保護 (新しい識別なら空)。参照実行器と
/// 統括の遅い経路の 1・2・4 バイトの読み書きの数を返す。
fn compare(seed: u64, case: Case, space: u64, translator: &mut Jit, kept: &mut Option<Kept>) -> Result<(u64, u64), String> {
    compare_counts(seed, case, space, translator, kept).map(|counts| (counts.reference, counts.slow))
}

/// 一つの場合の読み書きの数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Counts {
    /// 参照実行器の 1・2・4 バイトの読み書き。
    reference: u64,
    /// 統括の遅い経路の 1・2・4 バイトの読み書き。
    slow: u64,
    /// 統括の遅い経路の書き込み。
    stores: u64,
}

/// [`compare`] の、読み書きの数の全て。
fn compare_counts(seed: u64, mut case: Case, space: u64, translator: &mut Jit, kept: &mut Option<Kept>) -> Result<Counts, String> {
    case.ram.space = space;
    let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
    let mut reference_words = 0u64;
    let mut counted = sake_harness::Observed {
        bus: &mut ram,
        seen: |_, _, len: usize, _| {
            if fast_length(len) {
                reference_words = reference_words.checked_add(1).unwrap();
            }
        },
    };
    let expected = run(&mut cpu, &mut counted, case.gate, case.budget);
    let region = translator.engine_mut().region();
    let mut fast = FastRam::new(case.ram, region, kept.take().unwrap_or_else(Kept::new));
    let mut got_cpu: Cpu = case.cpu;
    let got = translator.run(&mut got_cpu, &mut fast, case.gate, case.budget).map_err(|error| format!("種 {seed}: {error:?}"))?;
    let (words, stores) = (fast.words, fast.stores);
    let (got_ram, left) = fast.finish();
    *kept = Some(left);
    // 速い経路の書き込みは世代を進めないので、世代は比べない (翻訳したコードの頁への書き込みは遅い
    // 経路を通って世代を進める。それが崩れれば、自分を書き換える場合の結果が参照実行器と違う)。
    if (expected, cpu) != (got, got_cpu) || got_ram.bytes != ram.bytes {
        return Err(format!("種 {seed} (最初の命令 {:?}): 参照 {expected:?} {cpu:?}、統括 {got:?} {got_cpu:?}、内容の一致 {}", case.first, got_ram.bytes == ram.bytes));
    }
    Ok(Counts { reference: reference_words, slow: words, stores })
}

/// ブロックが速い経路で引くアクセスの長さ (1・2・4 バイトと SSE の 8・16 バイト)。数える側は実装 (abi::fills) と
/// 別に書く。
fn fast_length(len: usize) -> bool {
    matches!(len, 1 | 2 | 4 | 8 | 16)
}

/// baseline の統括。
fn baseline() -> Jit {
    super::harness::jit(Limits::DEFAULT)
}

/// 種 `seeds` の場合を、種ごとに新しい統括 (`make`) の上で `rounds` 度ずつ (同じメモリの識別で。
/// 二度目からは最適化の段のブロックも走る) 比べ、参照実行器と統括の遅い経路の読み書きの数の合計を返す。
fn sweep(seeds: core::ops::Range<u64>, rewrite: bool, rounds: u32, make: fn() -> Jit) -> (u64, u64) {
    let (mut reference, mut slow) = (0u64, 0u64);
    for seed in seeds {
        let mut translator = make();
        let count = 1usize.checked_add(usize::try_from(seed % 40).unwrap()).unwrap();
        let mut kept = None;
        for _ in 0..rounds {
            let (r, s) = compare(seed, case(seed, count, rewrite), seed.checked_add(1).unwrap(), &mut translator, &mut kept).unwrap();
            reference = reference.checked_add(r).unwrap();
            slow = slow.checked_add(s).unwrap();
        }
    }
    (reference, slow)
}

/// 当たりが起きている: 遅い経路へ来た読み書きが、参照実行器の読み書きの 6 割より少ない (無作為な
/// 場合は短く、頁ごとの最初のアクセスは外れる)。
fn assert_hits((reference, slow): (u64, u64)) {
    assert!(reference > 3000, "参照実行器の読み書きが {reference} 回");
    assert!(slow.checked_mul(10).unwrap() < reference.checked_mul(6).unwrap(), "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");
}

/// baseline のブロックが、表で当たったアクセスを領域へ直に読み書きしても参照実行器と等しい。
#[test]
fn baseline_blocks_with_the_fast_path_run_the_same() {
    // 無作為な列には x87 の命令も入り、ブロックはその前で参照実行器へ抜ける。読み書きの数を
    // 確かめられるだけ集めるので、種を多めに取る。
    assert_hits(sweep(0..1800, false, 1, baseline));
}

/// 最適化の段のブロックが、表で当たったアクセスを領域へ直に読み書きしても参照実行器と等しい。
#[test]
fn optimized_blocks_with_the_fast_path_run_the_same() {
    assert_hits(sweep(0..1000, false, 2, eager));
}

/// SSE の命令の列 (広い読み書きは XMM の半分から直に書き、受け渡しの領域から直に読む) の最適化の段のブロックが、
/// 表で当たったアクセスを領域へ直に読み書きしても参照実行器と等しい。
#[test]
fn sse_blocks_with_the_fast_path_run_the_same() {
    let (mut reference, mut slow) = (0u64, 0u64);
    for seed in 0..1500u64 {
        let mut translator = eager();
        let count = 1usize.checked_add(usize::try_from(seed % 10).unwrap()).unwrap();
        let mut kept = None;
        for _ in 0..2 {
            let (r, s) = compare(seed, super::harness::sse_case(seed, count), seed.checked_add(1).unwrap(), &mut translator, &mut kept).unwrap();
            reference = reference.checked_add(r).unwrap();
            slow = slow.checked_add(s).unwrap();
        }
    }
    assert_hits((reference, slow));
}

/// `code` を CODE に置いて実行量 `budget` で、`make` の統括の上で `rounds` 度比べる。参照実行器と統括の
/// 遅い経路の読み書きの数 (最後の周の分)。
fn program(code: &[u8], budget: u64, rounds: u32, make: fn() -> Jit) -> (u64, u64) {
    let counts = program_counts(code, budget, rounds, make);
    (counts.reference, counts.slow)
}

/// [`program`] の、読み書きの数の全て。
fn program_counts(code: &[u8], budget: u64, rounds: u32, make: fn() -> Jit) -> Counts {
    let (ram, cpu) = super::harness::program(code);
    let first = sake_cpu::decode::decode(code, CODE).unwrap().op;
    let mut translator = make();
    let mut kept = None;
    let mut last = Counts { reference: 0, slow: 0, stores: 0 };
    for _ in 0..rounds {
        let case = Case { ram: ram.clone(), cpu, gate: None, budget, first };
        last = compare_counts(0, case, 1, &mut translator, &mut kept).unwrap();
    }
    last
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    /// 自分を書き換えるプログラムでも (翻訳したコードの頁への書き込みは遅い経路を通る)、速い経路の
    /// ブロックは参照実行器と等しい。
    #[test]
    fn fast_path_blocks_that_rewrite_their_code_run_the_same(seed in any::<u64>(), count in 1usize..48) {
        let mut translator = eager();
        let mut kept = None;
        for _ in 0..2 {
            let compared = compare(seed, case(seed, count, true), seed | 1, &mut translator, &mut kept);
            prop_assert!(compared.is_ok(), "{:?}", compared);
        }
    }
}

/// `code` を CODE に置いて基本の段で訳した最初のブロックの、一度に写す命令と埋める命令の数。
fn bulk_operators(code: &[u8]) -> (usize, usize) {
    let (mut ram, _) = super::harness::program(code);
    let head = sake_wasm::head::Head::new(sake_wasm::head::Imports::Memory);
    let block = sake_wasm::translate::translate(&mut ram, CODE, None, sake_wasm::TargetProfile::BASELINE, &head).unwrap();
    let (mut copies, mut fills) = (0usize, 0usize);
    for payload in wasmparser::Parser::new(0).parse_all(&block.wasm) {
        let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
        for op in body.get_operators_reader().unwrap() {
            let op = op.unwrap();
            copies = copies.checked_add(usize::from(matches!(op, wasmparser::Operator::MemoryCopy { .. }))).unwrap();
            fills = fills.checked_add(usize::from(matches!(op, wasmparser::Operator::MemoryFill { .. }))).unwrap();
        }
    }
    (copies, fills)
}

/// REP MOVS・REP STOS はどの幅でも頁の中の続く回を一度に写し (埋め)、繰り返さない形と 16 ビットの番地の形はしない。
#[test]
fn repeated_moves_and_stores_are_done_at_once() {
    for (code, expected) in [
        (&[0xF3u8, 0xA4][..], (1, 0)),
        (&[0xF3, 0xA5], (1, 0)),
        (&[0x66, 0xF3, 0xA5], (1, 0)),
        (&[0xF3, 0xAA], (0, 1)),
        (&[0xF3, 0xAB], (0, 1)),
        (&[0x66, 0xF3, 0xAB], (0, 1)),
        (&[0xA5], (0, 0)),
        (&[0xAB], (0, 0)),
        (&[0x67, 0xF3, 0xA5], (0, 0)),
        (&[0xF3, 0xAD], (0, 0)),
    ] {
        let code = [code, &[0xF4]].concat();
        assert_eq!(bulk_operators(&code), expected, "{code:x?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, ..ProptestConfig::default() })]

    /// REP MOVS・REP STOS は、まとめて進める経路 (emit/ops/string/bulk.rs) でも一回ずつの参照実行器と等しい: 幅・向き・
    /// 揃い・頁の境・重なり (別名の頁を通した重なりも)・コードの頁への書き込み・実行量の途中で切れる所を混ぜる。
    #[test]
    fn repeated_moves_and_stores_run_the_same(
        stos in any::<bool>(),
        width in 0usize..3,
        down in prop::bool::weighted(0.1),
        from in 0u32..0x3000,
        gap in prop_oneof![(-40i32..40).boxed(), (-0x1800i32..0x1800).boxed()],
        through_alias in any::<bool>(),
        ecx in prop_oneof![(0u32..12).boxed(), (0u32..3000).boxed()],
        eax in prop_oneof![any::<u8>().prop_map(|byte| u32::from_le_bytes([byte; 4])).boxed(), any::<u32>().boxed()],
        budget in prop_oneof![(1u64..40).boxed(), (1u64..4000).boxed()],
        fill in any::<u64>(),
    ) {
        let opcode: &[u8] = match (stos, width) {
            (false, 0) => &[0xF3, 0xA4],
            (false, 1) => &[0x66, 0xF3, 0xA5],
            (false, _) => &[0xF3, 0xA5],
            (true, 0) => &[0xF3, 0xAA],
            (true, 1) => &[0x66, 0xF3, 0xAB],
            (true, _) => &[0xF3, 0xAB],
        };
        let mut code = vec![if down { 0xFD } else { 0xFC }];
        code.extend(opcode);
        // 二度目は、一度目が表に載せた頁で走る。
        code.extend([0xBE, 0x00, 0x30, 0x00, 0x00]); // mov esi, DATA
        code.extend([0xB9, 0x40, 0x00, 0x00, 0x00]); // mov ecx, 64
        code.extend(opcode);
        code.push(0xF4);
        let (mut ram, mut cpu) = super::harness::program(&code);
        let mut rng = sake_harness::Rng::new(fill);
        let start = usize::try_from(DATA.checked_sub(CODE).unwrap()).unwrap();
        for byte in &mut ram.bytes[start..] {
            *byte = rng.byte();
        }
        let source = DATA.wrapping_add(from);
        cpu.set_reg(sake_cpu::Reg::Esi, source);
        let target = source.wrapping_add_signed(gap);
        // 別名の頁 ALIAS は、読む側の頁を写す。
        let target = if through_alias {
            ram.mem.alias = Some(sake_harness::Alias { page: super::harness::ALIAS, of: source & !0xFFF });
            super::harness::ALIAS | (target & 0xFFF)
        } else {
            target
        };
        cpu.set_reg(sake_cpu::Reg::Edi, target);
        cpu.set_reg(sake_cpu::Reg::Ecx, ecx);
        cpu.set_reg(sake_cpu::Reg::Eax, eax);
        let first = sake_cpu::decode::decode(&code, CODE).unwrap().op;
        for (make, rounds) in TIERS {
            let mut translator = make();
            let mut kept = None;
            for _ in 0..rounds {
                let case = Case { ram: ram.clone(), cpu, gate: None, budget, first };
                let compared = compare(fill, case, 1, &mut translator, &mut kept);
                prop_assert!(compared.is_ok(), "{:?}", compared);
            }
        }
    }
}
