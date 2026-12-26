//! 64 ビットの CPU のブロックの試験の共通の部分: 持ち上げたブロックとその変換を実行し、参照実行器と止まり方・状態・メモリまで比べる。

use sake_cpu::exec::BlockLimit;
use sake_harness::{Flat, Rng};
use sake_isa::{Addr64, Gate};
use sake_harness::wide::{CODE, Case, Guest as Reference, reference};
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::eval::wide::{Guest, Ran, eval_watched};
use sake_ssa::Rounding;
use sake_ssa::ir::{Block, Node, Stop};
use sake_ssa::isa::{Isa, Statepoint};
use sake_ssa::lift::{Ending, Outline};
use sake_ssa::simplify::{simplify, simplify_owned};

use super::harness::{length, some_limit};
use super::smt::simplify_is_equivalent;

/// 番地から、多くてこの数の命令を持ち上げる関数。
pub(super) type Lift<M> = fn(&mut Flat, u64, BlockLimit) -> Block<M>;

/// 種 `seed` から、持ち上げる命令が最大 `count` 個の場合を作る ([`sake_harness::wide::case`])。
pub(super) fn case<M: Guest<Cpu: Reference>>(lift: Lift<M>, seed: u64, count: usize) -> Case<M::Cpu> {
    sake_harness::wide::case(seed, count, |ram, pc| {
        let block = lift(ram, pc, BlockLimit::ONE);
        (block.steps.len() == 1).then_some(block.stop == Stop::Branch)
    })
}

/// ブロックを実行して、参照実行器と比べる。参照の結果を返す。
fn compare<M: Guest<Cpu: Reference>>(name: &str, block: &Block<M>, case: &Case<M::Cpu>) -> Ran<M::Cpu> {
    let mut got_ram = case.ram.clone();
    let got = eval_watched(block, &case.cpu, &mut got_ram, |_| false).unwrap_or_else(|refused| panic!("{name}: {refused:?}"));
    let mut expected_ram = case.ram.clone();
    let sake_harness::wide::Ran { steps, cpu, left, rewritten } = reference(&case.cpu, &mut expected_ram, got.steps, (block.start, block.end));
    assert!(!left && (got.left || got.rewritten || got.steps == block.steps.len()), "{name}: 止まり方が違う (参照 {steps} 個 {left}、ブロック {got:?})");
    // 途中で止まったら、次の命令は、完了しないか、参照実行器へ戻してよいもの。
    let expected = Ran { steps, cpu, left: got.left, rewritten };
    assert!(!got.left || cpu.declines(&mut expected_ram.clone()) || !{ cpu }.step(&mut expected_ram.clone()), "{name}: 完了する命令の前で止まった {}", cpu.shown());
    assert!(
        expected == got && expected_ram == got_ram,
        "{name}: 入口 {}\n参照 {} {left} {rewritten} {}\nブロック {} {} {} {}\nメモリの一致 {}\n命令のバイト {:x?}",
        case.cpu.shown(),
        steps,
        expected.cpu.shown(),
        got.steps,
        got.left,
        got.rewritten,
        got.cpu.shown(),
        expected_ram == got_ram,
        case.ram.bytes[..case.len].chunks(4).collect::<Vec<_>>(),
    );
    expected
}

/// 種 `seed` の場合を持ち上げたブロックと、その変換が参照実行器と同じに動く。持ち上げたブロックと、簡約したブロックと、結果。
pub(super) fn rewrites_match<M: Guest<Cpu: Reference>>(lift: Lift<M>, seed: u64, case: &Case<M::Cpu>) -> (Block<M>, Block<M>, Ran<M::Cpu>) {
    let block = lift(&mut case.ram.clone(), CODE, BlockLimit::MAX);
    assert!(block.well_formed(), "種 {seed}: 約束が成り立たない");
    let ran = compare(&format!("種 {seed} (持ち上げ)"), &block, case);
    let simple = simplify(&block);
    assert_eq!(simplify_owned(block.clone()), simple, "種 {seed}: 所有版と借用版");
    assert!(simple.well_formed(), "種 {seed}: 簡約で約束が崩れた");
    assert!(simplify(&simple) == simple, "種 {seed}: 二度目の簡約でブロックが変わった");
    compare(&format!("種 {seed} (簡約)"), &simple, case);
    let deduped = simplify(&dedupe_loads(&simple));
    compare(&format!("種 {seed} (重複ロードの削減)"), &deduped, case);
    (block, simple, ran)
}

/// 種の範囲の場合を試し、完了した命令を `seen` へ渡す。(持ち上げた値の数, 簡約した後の値の数, 完了した命令, 途中で止まった・
/// 書き換えた・分岐で終わったブロックの数)。
pub(super) fn sweep<M: Guest<Cpu: Reference>>(lift: Lift<M>, seeds: core::ops::Range<u64>, length: impl Fn(u64) -> usize, mut seen: impl FnMut(&Case<M::Cpu>, usize)) -> [usize; 6] {
    let mut tally = [0usize; 6];
    for seed in seeds {
        let case = case(lift, seed, length(seed));
        let (block, simple, ran) = rewrites_match(lift, seed, &case);
        let counts = [block.nodes.len(), simple.nodes.len(), ran.steps, usize::from(ran.left), usize::from(ran.rewritten), usize::from(block.stop == Stop::Branch)];
        tally.iter_mut().zip(counts).for_each(|(sum, count)| *sum = sum.strict_add(count));
        seen(&case, ran.steps);
    }
    tally
}

/// 境界と上限を渡して持ち上げる関数。
type LiftWithin<M> = fn(&mut Flat, u64, Option<Gate<Addr64>>, BlockLimit, Rounding) -> Block<M>;
/// 同じ引数の外形を求める関数。
type OutlineWithin = fn(&mut Flat, Addr64, Option<Gate<Addr64>>, BlockLimit) -> Outline<Addr64>;

/// 持ち上げたブロックの最後の命令の後の番地が、定数か定数どうしの選択なら、その全て。
fn ways<M: Isa<Word = u64>>(block: &Block<M>) -> Option<Vec<u64>> {
    let next = block.steps.last()?.after().next();
    match block.node(next)? {
        Node::Const(to) => Some(vec![to]),
        Node::Select(_, a, b) => Some(vec![block.constant(a)?, block.constant(b)?]),
        Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Wide(..) | Node::Packed(_) => None,
    }
}

/// 解読だけで求めた外形は、同じ引数で持ち上げたブロックと先頭・終わり・命令の数が等しく、行き先はそのブロックの行き先を全て含む
/// (境界・上限・分岐・持ち上げない命令のどれで終わっても)。どの終わり方も現れる。
pub(super) fn outlines_agree<M: Guest<Cpu: Reference> + Isa<Word = u64>>(lift: LiftWithin<M>, outline: OutlineWithin) {
    let mut rng = Rng::new(0x0A71);
    let (mut endings, mut gated) = ([0usize; 6], 0usize);
    for seed in 0..12_000u64 {
        let (got, stop) = outline_agrees(lift, outline, seed, &mut rng);
        let count = match got.ending {
            Ending::Through => &mut endings[0],
            Ending::Jump(_) => &mut endings[1],
            Ending::Fork(_) => &mut endings[2],
            Ending::Call(_) => &mut endings[3],
            Ending::Return => &mut endings[4],
            Ending::Elsewhere => &mut endings[5],
        };
        *count = count.strict_add(1);
        gated = gated.strict_add(usize::from(stop == Stop::Gate));
    }
    assert!(endings.into_iter().all(|count| count > 0) && gated > 100, "偏っている: {endings:?}、境界 {gated}");
}

/// 100 個の種の無作為な命令の列のブロックで、簡約の前後は全ての入口の状態で同値である。
pub(super) fn random_blocks_simplify<M: Guest<Cpu: Reference>>(lift: Lift<M>) {
    simplify_is_equivalent(0..100, |seed| {
        let case = case(lift, seed.wrapping_add(10_000), length(seed, 12));
        lift(&mut case.ram.clone(), CODE, BlockLimit::MAX)
    });
}

/// 境界の値を全ての欄に並べた、倍精度と単精度の値。
pub(super) fn edges() -> [Vec<u128>; 2] {
    // 1 のすぐ下、1 のすぐ上、最小の正規化数、その二倍、最大の非正規化数、最大の正規化数、単精度の最小の正規化数へ切り上がる値、整数の範囲の端。
    let doubles = [
        0, 1 << 63, 0x3FEF_FFFF_FFFF_FFFF, 0x3FF0_0000_0000_0000, 0x3FF0_0000_0000_0001, 0x0010_0000_0000_0000, 0x0010_0000_0000_0001, 0x0020_0000_0000_0000, 0x000F_FFFF_FFFF_FFFF, 1, 0x7FEF_FFFF_FFFF_FFFF,
        0x380F_FFFF_FFFF_FFFF, 0x380F_FFFF_C000_0000, 0x3810_0000_0000_0000, 0x47EF_FFFF_E000_0000, 0x47EF_FFFF_F000_0000, 0x3690_0000_0000_0000, 0x41DF_FFFF_FFC0_0000, 0x41DF_FFFF_FFE0_0000,
        0x41E0_0000_0000_0000, 0xC1E0_0000_0000_0000, 0xC1E0_0000_0010_0000, 0xC1E0_0000_0020_0000, 0x43DF_FFFF_FFFF_FFFF, 0x43E0_0000_0000_0000, 0xC3E0_0000_0000_0000, 0xC3E0_0000_0000_0001,
        0x7FF0_0000_0000_0000, 0xFFF0_0000_0000_0000, 0x7FF8_0000_0000_0000, 0x7FF0_0000_0000_0001, 0x4000_0000_0000_0000,
    ];
    let singles: [u32; 24] = [
        0, 1 << 31, 0x3F7F_FFFF, 0x3F80_0000, 0x3F80_0001, 0x0080_0000, 0x0080_0001, 0x0100_0000, 0x007F_FFFF, 1, 0x7F7F_FFFF, 0x4EFF_FFFF, 0x4F00_0000, 0xCF00_0000, 0xCF00_0001, 0x5EFF_FFFF, 0x5F00_0000,
        0xDF00_0000, 0xDF00_0001, 0x7F80_0000, 0xFF80_0000, 0x7FC0_0000, 0x7F80_0001, 0x4000_0000,
    ];
    let doubles = doubles.map(|bits: u64| u128::from(bits) << 64 | u128::from(bits)).into();
    let singles = singles.map(|bits| (0..4).fold(0, |value, _| value << 32 | u128::from(bits))).into();
    [doubles, singles]
}

/// 仮数の幅の前後までの整数か、それに小さい 2 の冪の分数を足した値の、十進の文字列。
pub(super) fn number(rng: &mut Rng) -> String {
    let unused = [62, 60, 52, 41, 40, 39, 32, 12, 11, 10, 1][usize::try_from(rng.below(11)).unwrap()];
    let sign = if rng.chance() { "-" } else { "" };
    let fraction = ["", "", ".5", ".0625"][usize::try_from(rng.below(4)).unwrap()];
    format!("{sign}{}{fraction}", rng.next() >> unused)
}

/// 種 `seed` の場合の外形が、持ち上げたブロックと合う。外形と、ブロックの終わった理由。
pub(super) fn outline_agrees<M: Guest<Cpu: Reference> + Isa<Word = u64>>(lift: LiftWithin<M>, outline: OutlineWithin, seed: u64, rng: &mut Rng) -> (Outline<Addr64>, Stop) {
    let case: Case<M::Cpu> = sake_harness::wide::case(seed, length(seed, 8), |ram, pc| {
        let block = lift(ram, pc, None, BlockLimit::ONE, Rounding::Rounded);
        (block.steps.len() == 1).then_some(block.stop == Stop::Branch)
    });
    let gate = (rng.below(4) == 0).then(|| {
        let at = Addr64::new(CODE).wrapping_add(rng.below(8).wrapping_mul(4));
        Gate { first: at, last: at }
    });
    let limit = some_limit(rng);
    let block = lift(&mut case.ram.clone(), CODE, gate, limit, Rounding::Rounded);
    let got = outline(&mut case.ram.clone(), Addr64::new(CODE), gate, limit);
    assert_eq!((got.start.get(), got.end.get(), got.insts), (block.start, block.end, block.steps.len()), "種 {seed} {gate:?}");
    assert_eq!(matches!(got.ending, Ending::Through), block.stop != Stop::Branch, "種 {seed}: {got:?}");
    let targets: Vec<u64> = got.targets().map(Addr64::get).collect();
    match (got.ending, ways(&block)) {
        // 前の命令が決めた値で行き先が定数になることはあるが、最後の命令のバイトだけでは決まらない。
        (Ending::Return | Ending::Elsewhere, _) => assert!(targets.is_empty(), "種 {seed}: {got:?}"),
        (_, Some(ways)) => assert!(ways.iter().all(|way| targets.contains(way)), "種 {seed}: {got:?} {ways:x?}"),
        (_, None) => assert_eq!(got.insts, 0, "種 {seed}: {got:?}"),
    }
    (got, block.stop)
}
