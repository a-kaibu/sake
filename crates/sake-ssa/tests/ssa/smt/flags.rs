//! 遅延したフラグの意味を三つの検証の問いが見落とさない。

use sake_cpu::{Flags, Width, inst::Atomicity};
use sake_ssa::{arm64, x64};
use sake_ssa::ir::{Block, Kind, Lazy, LazyKind, LazyOp, Node, State, Step, Stop, V128, Value};
use sake_ssa::isa::{Entry, Isa, LazyFlags};
use sake_ssa::smt::{equivalence, linear_equivalence, outcome};
use super::super::harness::z3;

fn x86_block(op: LazyOp, a: u32, b: u32, prior: u32, placeholder: u32) -> Block {
    let after = State { regs: [Value(4); 8], flags: Value(3), eip: Value(4) };
    let lazy = Some(Lazy { op, a: Value(0), b: Value(1), prior: Value(2) });
    Block {
        start: 0, end: 1, nodes: vec![Node::Const(a), Node::Const(b), Node::Const(prior), Node::Const(placeholder), Node::Const(0)],
        effects: vec![], steps: vec![Step { first: 0, end: 0, after, atomicity: Atomicity::Plain, lazy }], stop: Stop::Branch,
    }
}

fn wide_block<M: Isa<Word = u64>>(state: M::State, op: M::LazyOp, a: u64, b: u64, prior: u64, placeholder: u64) -> Block<M> {
    let vector = M::Input::all().find(|input| input.kind() == Kind::Vector).unwrap();
    let lazy = Some(Lazy { op, a: Value(0), b: Value(1), prior: Value(2) });
    Block {
        start: 0, end: 1, nodes: vec![Node::Const(a), Node::Const(b), Node::Const(prior), Node::Const(placeholder), Node::Const(0), Node::Input(vector)],
        effects: vec![], steps: vec![Step { first: 0, end: 0, after: state, atomicity: Atomicity::Plain, lazy }], stop: Stop::Branch,
    }
}

fn x64_state() -> x64::State {
    x64::State { regs: [Value(4); 16], flags: Value(3), rip: Value(4), xmm: [V128(Value(5)); 16] }
}

fn arm_state() -> arm64::State {
    arm64::State { x: [Value(4); 31], sp: Value(4), nzcv: Value(3), tpidr: Value(4), held: [Value(4); 2], status: Value(4), pc: Value(4), v: [V128(Value(5)); 32] }
}

fn query<M: Isa>(queries: &mut Vec<String>, a: &Block<M>, b: &Block<M>) {
    assert!(a.well_formed());
    assert!(b.well_formed());
    queries.push(equivalence(a, b).unwrap());
    queries.push(linear_equivalence(a, b).unwrap());
}

fn x86_query(queries: &mut Vec<String>, a: &Block, b: &Block) {
    query(queries, a, b);
    queries.push(outcome(a, b).unwrap());
}

/// 形が同じでも lazy の引数・prior・CF を変えれば、三つの問いが差を見つける。
#[test]
fn lazy_flag_differences_are_visible_to_all_smt_queries() {
    let op = LazyOp { kind: LazyKind::Add, width: Width::W32, keeps_carry: false };
    let a = x86_block(op, 0, 0, 3, 2);
    let b = x86_block(op, 1, 0, 3, 2);
    let changed_prior = x86_block(op, 0, 0, 3 | Flags::DF, 2);
    let kept_carry = x86_block(LazyOp { keeps_carry: true, ..op }, 0, 0, 3, 2);
    let mut queries = Vec::new();
    for b in [&b, &changed_prior, &kept_carry] {
        x86_query(&mut queries, &a, b);
    }
    let mut left = a.clone();
    let mut right = a.clone();
    left.steps[0].after.regs[0] = Value(3);
    right.steps[0].after.regs[0] = Value(3);
    right.nodes[3] = Node::Const(3);
    x86_query(&mut queries, &left, &right);
    let answers = z3(&queries);
    assert_eq!(answers, vec!["sat"; queries.len()]);
}

fn wide_recipes<M: Isa<Word = u64>>(queries: &mut Vec<String>, state: M::State, ops: impl IntoIterator<Item = M::LazyOp>, placeholder: u64) {
    for op in ops {
        for (a, b, prior) in [(0, 0, 0), (0x7fff_ffff_ffff_ffff, 1, 3), (u64::MAX, 1, 0xffff_ffff), (u64::MAX, 0, 3), (u64::from(u32::MAX), 0, 3), (0x80, 0x7f, 0x812)] {
            let lazy = wide_block::<M>(state, op, a, b, u64::from(prior), placeholder);
            let mut eager = lazy.clone();
            eager.steps[0].lazy = None;
            eager.nodes[3] = Node::Const(u64::from(op.flags(a, b, prior)));
            query(queries, &lazy, &eager);
        }
    }
}

/// 遅延と実体化の形が違っても、同じフラグなら同じ意味。
#[test]
fn all_lazy_flag_recipes_match_the_reference_in_smt() {
    let mut queries = Vec::new();
    for op in LazyOp::ALL {
        // シフトは引数が幅に収まり回数が 0 でないのが契約 (0 ならフラグを変えないので遅延の形にならない)。
        let shift = matches!(op.kind, LazyKind::Shl | LazyKind::Shr | LazyKind::Sar);
        for (a, b, prior) in [(0, 0, 0), (0x7fff_ffff, 1, 3), (u32::MAX, 1, 0xffff_ffff), (0x80, 0x7f, 0x812)] {
            let b = if shift { b % 31 + 1 } else { b };
            let a = if shift { a & op.width.mask() } else { a };
            let lazy = x86_block(op, a, b, prior, 2);
            let mut eager = lazy.clone();
            eager.steps[0].lazy = None;
            eager.nodes[3] = Node::Const(op.flags(u64::from(a), u64::from(b), prior));
            if shift {
                // 変数の回数のシフトは線形の問いに書けないので、ビット列の問いだけ。
                queries.push(equivalence(&lazy, &eager).unwrap());
                queries.push(outcome(&lazy, &eager).unwrap());
            } else {
                x86_query(&mut queries, &lazy, &eager);
            }
        }
    }
    let x64_ops = (1..=40).map(|code| <x64::X64 as Isa>::LazyOp::from_code(code).unwrap());
    wide_recipes::<x64::X64>(&mut queries, x64_state(), x64_ops, 2);
    wide_recipes::<arm64::Arm64>(&mut queries, arm_state(), arm64::LazyNzcv::ALL, 0);
    let answers = z3(&queries);
    assert_eq!(answers, vec!["unsat"; queries.len()]);
}

/// 64 ビット ADC: 入力 CF が二段目の加算だけを桁上がりさせる場合と、
/// 32 ビットの境を越えるだけで桁上がりさせない場合を両方確かめる。
#[test]
fn adc64_carry_is_compared_at_the_word_width() {
    let op = <x64::X64 as Isa>::LazyOp::from_code(31).unwrap();
    assert_eq!(op.recipe(), sake_ssa::isa::FlagRecipe::X86(LazyKind::Adc, 64));
    assert_ne!(op.defines() & Flags::CF, 0);
    let mut queries = Vec::new();
    for (a, cf) in [(u64::MAX, Flags::CF), (u64::from(u32::MAX), 0)] {
        let prior = 3;
        let expected = op.flags(a, 0, prior);
        assert_eq!(expected & Flags::CF, cf);
        let lazy = wide_block::<x64::X64>(x64_state(), op, a, 0, u64::from(prior), 2);
        let mut eager = wide_block::<x64::X64>(x64_state(), op, a, 0, u64::from(prior), u64::from(expected));
        eager.steps[0].lazy = None;
        query(&mut queries, &lazy, &eager);
        eager.nodes[3] = Node::Const(u64::from(expected ^ Flags::CF));
        query(&mut queries, &lazy, &eager);
    }
    assert_eq!(z3(&queries), ["unsat", "unsat", "sat", "sat"].repeat(2));
}

/// wide の prior が u32 に入らない場合、または x64 の statepoint の旗の欄が u32 に入らない場合は Refused。
#[test]
fn wide_lazy_flag_validity_is_visible_to_smt() {
    let mut queries = Vec::new();
    let op = <x64::X64 as Isa>::LazyOp::from_code(1).unwrap();
    let good = wide_block::<x64::X64>(x64_state(), op, 0, 0, 2, 2);
    let bad_prior = wide_block::<x64::X64>(x64_state(), op, 0, 0, 0x1_0000_0002, 2);
    let bad_placeholder = wide_block::<x64::X64>(x64_state(), op, 0, 0, 2, 0x1_0000_0002);
    query(&mut queries, &good, &bad_prior);
    query(&mut queries, &good, &bad_placeholder);
    let op = arm64::LazyNzcv::ALL[0];
    let good = wide_block::<arm64::Arm64>(arm_state(), op, 0, 0, 0, 0);
    let bad_prior = wide_block::<arm64::Arm64>(arm_state(), op, 0, 0, 0x1_0000_0000, 0);
    query(&mut queries, &good, &bad_prior);
    let different = wide_block::<arm64::Arm64>(arm_state(), op, 1, 0, 0, 0);
    query(&mut queries, &good, &different);
    let answers = z3(&queries);
    assert_eq!(answers, vec!["sat"; queries.len()]);
    let placeholder = wide_block::<arm64::Arm64>(arm_state(), op, 0, 0, 0, 0x1_0000_0000);
    let mut queries = Vec::new();
    query(&mut queries, &good, &placeholder);
    assert_eq!(z3(&queries), vec!["unsat"; queries.len()]);
}
