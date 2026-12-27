//! 定数の演算を SMT に尋ねる試験。

use sake_ssa::ir::{Bin, Block, Node, Un, Value, Wide};
use sake_ssa::isa::{Word, X86};
use sake_ssa::smt::equivalence;
use sake_ssa::x64::X64;
use crate::harness::{Rng, z3};
use super::{Probe, constant_block, marks, small, word};

/// 定数を計算するブロック `computed` が値 `result` の定数と同値で (`unsat`)、1 違う定数とは同値でない (`sat`)
/// ことを問う二つの問いと、その答え (名前 `label`) を足す。
pub(super) fn ask_constant<M: Probe>(queries: &mut Vec<String>, expected: &mut Vec<String>, computed: &Block<M>, result: M::Word, label: &str) {
    for (value, answer) in [(result, "unsat"), (result.wrapping_add(M::Word::from(1)), "sat")] {
        queries.push(equivalence(computed, &constant_block(vec![Node::Const(value)], Value(0))).unwrap());
        expected.push(format!("{label} = {value:#x}: {answer}"));
    }
}

pub(super) fn operations_are_asked_right<M: Probe>() {
    let mut rng = Rng::new(3);
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    let (bits, [zero, one, top]) = marks::<M::Word>();
    for round in 0..40u32 {
        for op in Bin::ALL {
            let a = word(&mut rng);
            // シフトの量が一語のビットの数以上の場合も含める。
            let b = if round % 4 == 0 { small(&mut rng, bits.strict_mul(2)) } else { word(&mut rng) };
            let result = op.apply(a, b);
            let computed = constant_block::<M>(vec![Node::Const(a), Node::Const(b), Node::Bin(op, Value(0), Value(1))], Value(2));
            ask_constant(&mut queries, &mut expected, &computed, result, &format!("{op:?} {a:#x} {b:#x}"));
        }
        for op in Un::ALL {
            // 上か下に 0 のビットが続く値と 0。
            let (by, a) = (u32::try_from(rng.below(u64::from(bits))).unwrap(), word::<M::Word>(&mut rng));
            let a = match round % 3 {
                0 => a.wrapping_shl(by),
                1 => a.wrapping_shr(by),
                _ if round < 3 => zero,
                _ => a,
            };
            let computed = constant_block::<M>(vec![Node::Const(a), Node::Un(op, Value(0))], Value(1));
            ask_constant(&mut queries, &mut expected, &computed, op.apply(a), &format!("{op:?} {a:#x}"));
        }
        for op in Wide::ALL {
            // 0 で割る、商が収まらない (上位が除数以上、最小の数 / -1)、収まる (上位が小さい) 場合を回す。
            let (hi, lo, divisor) = match round % 5 {
                0 => (word(&mut rng), word(&mut rng), zero),
                1 => (top, zero, M::Word::MAX),
                2 => (word::<M::Word>(&mut rng).wrapping_shr(bits / 2), word(&mut rng), word::<M::Word>(&mut rng) | one.wrapping_shl(bits / 2)),
                3 => (M::Word::MAX, word::<M::Word>(&mut rng) | top, word::<M::Word>(&mut rng) | one),
                _ => (word(&mut rng), word(&mut rng), word(&mut rng)),
            };
            let result = op.apply(hi, lo, divisor);
            let computed = constant_block::<M>(vec![Node::Const(hi), Node::Const(lo), Node::Const(divisor), Node::Wide(op, Value(0), Value(1), Value(2))], Value(3));
            ask_constant(&mut queries, &mut expected, &computed, result, &format!("{op:?} {hi:#x}:{lo:#x} / {divisor:#x}"));
        }
        let (c, a, b): (M::Word, M::Word, M::Word) = (small(&mut rng, 2), word(&mut rng), word(&mut rng));
        let picked = if c == zero { b } else { a };
        let select = constant_block::<M>(vec![Node::Const(c), Node::Const(a), Node::Const(b), Node::Select(Value(0), Value(1), Value(2))], Value(3));
        queries.push(equivalence(&select, &constant_block(vec![Node::Const(picked)], Value(0))).unwrap());
        expected.push(format!("select {c:#x} {a:#x} {b:#x}: unsat"));
    }
    let answers = z3(&queries);
    assert_eq!(answers.len(), expected.len());
    for (answer, expected) in answers.iter().zip(&expected) {
        assert!(expected.ends_with(answer.as_str()), "{expected} のはずが {answer}");
    }
}

/// 問いの式の意味は実行 (Bin::apply、Un::apply、選択) と同じである: 定数の演算と、その値の定数は同値で、
/// 1 違う定数は同値でない。
#[test]
pub(super) fn smt_operations_mean_what_eval_computes() {
    operations_are_asked_right::<X86>();
    operations_are_asked_right::<X64>();
}
