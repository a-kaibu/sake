//! 定数の除算を乗算にする書き換えの試験。

use sake_ssa::ir::{Bin, Block, Node, Value, Wide};
use sake_ssa::isa::{Statepoint, Word, X86};
use sake_ssa::simplify::{simplify, unsigned_magic};
use sake_ssa::smt::linear_equivalence;
use sake_ssa::x64::X64;
use crate::harness::{Rng, z3};
use crate::smt::all_unsat;
use super::{Probe, constant_block, marks, word};

/// 定数で割る、被除数が一語に収まる割り算 (符号なしは上位 0、符号つきは上位が下位の符号の続き) を `op` で問う
/// ブロック: 入口の一つ目のレジスタを被除数にする。
pub(super) fn narrow_division<M: Probe>(op: Wide, divisor: M::Word) -> Block<M> {
    let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
    let hi = if signed { Node::Bin(Bin::Sar, Value(0), Value(1)) } else { Node::Const(M::Word::from(0)) };
    let most = Node::Const(M::Word::from(M::Word::BITS.strict_sub(1)));
    constant_block(vec![Node::Input(M::FIRST), most, hi, Node::Const(divisor), Node::Wide(op, Value(2), Value(0), Value(3))], Value(4))
}

/// 商のブロック `block` (statepoint の値が商、入口の一つ目のレジスタが被除数) に、余り `被除数 - 商 × divisor` を足したブロック。
pub(super) fn then_remainder<M: Probe>(mut block: Block<M>, divisor: M::Word) -> Block<M> {
    let n = Value(u32::try_from(block.nodes.iter().position(|node| *node == Node::Input(M::FIRST)).unwrap()).unwrap());
    let quotient = block.steps[0].after.values().next().unwrap();
    let at = u32::try_from(block.nodes.len()).unwrap();
    block.nodes.extend([Node::Const(divisor), Node::Bin(Bin::Mul, quotient, Value(at)), Node::Bin(Bin::Sub, n, Value(at.strict_add(1)))]);
    block.steps[0].after = block.steps[0].after.map(|value| if value == quotient { Value(at.strict_add(2)) } else { value });
    block
}

/// 符号なしで `divisor` (2 の冪でない 3 以上の値) で割るブロックと、それを置き換えた、掛ける数だけを 1 ずらした誤ったブロック。
pub(super) fn wrong_multiplier<M: Probe>(divisor: M::Word) -> [Block<M>; 2] {
    let block = narrow_division::<M>(Wide::DivU, divisor);
    let mut wrong = simplify(&block);
    let multiplier = unsigned_magic(divisor).unwrap().multiplier;
    let at = wrong.nodes.iter().position(|node| *node == Node::Const(multiplier)).unwrap();
    wrong.nodes[at] = Node::Const(multiplier.wrapping_sub(M::Word::from(1)));
    [block, wrong]
}

/// 符号なしの除数 `divisor` の「掛ける数」の式は、被除数 `n` の割り算と同じ値になる (2 の冪と 3 より小さい除数には無い)。
pub(crate) fn multiplier_divides<W: Word>(n: W, divisor: W) {
    let wide: u128 = divisor.into();
    let Some(magic) = unsigned_magic(divisor) else {
        assert!(wide < 3 || wide.is_power_of_two(), "{divisor:#x} の掛ける数が無い");
        return;
    };
    let top = Bin::MulHighU.apply(n, magic.multiplier);
    let sum = if magic.add { top.wrapping_add(n.wrapping_sub(top).wrapping_shr(1)) } else { top };
    let all: u128 = n.into();
    assert_eq!(sum.wrapping_shr(magic.shift).into(), all.checked_div(wide).unwrap(), "{n:#x} / {divisor:#x}");
}

/// 除数 `divisor` の商 `op` とその置き換えの、整数の算術の問い (`unsat` と答えられる)。符号つきの -1 は置き換えないので、符号なしで問う。
pub(crate) fn division_query<M: Probe>(op: Wide, divisor: M::Word) -> String {
    let block = narrow_division::<M>(if divisor == M::Word::MAX { Wide::DivU } else { op }, divisor);
    linear_equivalence(&block, &simplify(&block)).unwrap()
}

pub(super) fn divisions_become_multiplications<M: Probe>() {
    let mut rng = Rng::new(11);
    let (bits, [zero, one, top]) = marks::<M::Word>();
    let negative = |k: M::Word| zero.wrapping_sub(k);
    let edges: Vec<M::Word> = [0u32, 1, 2, 3, 7, 10, 100, 641, 1000, 0x7FFF, 0x8000, 0xFFFF, 0x10000]
        .map(M::Word::from)
        .into_iter()
        .chain([top.wrapping_sub(one.wrapping_add(one)), top.wrapping_sub(one), top, top | one, M::Word::MAX.wrapping_sub(one), M::Word::MAX])
        .collect();
    let mut divisors: Vec<M::Word> = (0..=64).map(M::Word::from).chain(edges.iter().copied()).collect();
    for _ in 0..64 {
        for top in [zero, top] {
            let random = word::<M::Word>(&mut rng);
            divisors.push(random.wrapping_shr(rng.word()) | top);
        }
    }
    divisors.extend((1..=64).map(|k| negative(M::Word::from(k))));
    let mut pairs = Vec::new();
    for divisor in divisors {
        for op in Wide::ALL {
            let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
            let block = narrow_division::<M>(op, divisor);
            let simple = simplify(&block);
            let kept = divisor == zero || (signed && divisor == M::Word::MAX);
            let divides = simple.nodes.iter().any(|node| matches!(node, Node::Wide(..)));
            assert_eq!(divides, kept, "{op:?} {divisor:#x}: {:?}", simple.nodes);
            for round in 0..256 {
                let n = match edges.get(round / 2) {
                    Some(edge) if round % 2 == 0 => *edge,
                    Some(edge) => negative(*edge),
                    None => word(&mut rng),
                };
                let hi = if signed { n.wrapping_sar(bits.strict_sub(1)) } else { zero };
                assert_eq!(M::run(&simple, n), op.apply(hi, n, divisor), "{op:?} {n:#x} / {divisor:#x}");
            }
            // z3 で全ての被除数について確かめる (定数を掛け・割るだけなので整数の線形算術の問いにする)。余りは、
            // 置き換えた式が「被除数 - 置き換えた商 × 除数」であることを確かめ、商の同値と合わせて示す (余りの
            // 定義は被除数 - 商 × 除数そのもの)。余りの式を元の割り算と直に比べる問いは、符号つきで 10 秒を超える。
            let quotient = match op {
                Wide::RemU => Some(Wide::DivU),
                Wide::RemS => Some(Wide::DivS),
                Wide::DivU | Wide::DivS | Wide::OverU | Wide::OverS => None,
            };
            match quotient {
                Some(div) if !kept => {
                    pairs.push((format!("{op:?} {divisor:#x}"), simple, then_remainder(simplify(&narrow_division(div, divisor)), divisor)));
                }
                Some(_) | None => pairs.push((format!("{op:?} {divisor:#x}"), block, simple)),
            }
        }
    }
    all_unsat(&pairs, linear_equivalence, "割り算と置き換えた式が同値でない");
    // 問いは誤りを見つける: 掛ける数を 1 ずらした式は、どの除数でも同値でない。
    let mut wrong = Vec::new();
    for divisor in [3u32, 7, 10, 641, 1000, 0x7FFF_FFFF].map(M::Word::from) {
        let [block, simple] = wrong_multiplier::<M>(divisor);
        wrong.push(linear_equivalence(&block, &simple).unwrap());
    }
    assert!(z3(&wrong).iter().all(|answer| answer == "sat"), "掛ける数をずらした式を同値と答えた");
}

/// 定数で割る DIV・IDIV (被除数が一語に収まる形) は、簡約で掛け算とシフトになり (割り算が残らない)、どの
/// 被除数でも割り算と同じ値になる: 境目と無作為な被除数を実行して比べ、z3 で全ての被除数について確かめる。0 で割るもの
/// と、符号つきで -1 で割るもの (最小の数 / -1 が #DE) は割り算のまま残る。
#[test]
pub(super) fn constant_divisions_become_multiplications() {
    divisions_become_multiplications::<X86>();
}

/// 64 ビットの割り算でも同じ。
#[test]
pub(super) fn constant_divisions_of_64_bits_become_multiplications() {
    divisions_become_multiplications::<X64>();
}
