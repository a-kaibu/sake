//! 128 ビットの値の演算: 実行の値が、欄を整数の列にして書いた定義と同じで、問いの式の意味が実行と同じであり、簡約が値を変えず、
//! 一語の値と取り違えたブロックは約束に合わない。

use sake_isa::Sign;
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::{Lane, Shift};
use sake_harness::wide::{floats, vector};
use sake_harness::Rng;
use sake_ssa::eval::wide::eval_watched;
use sake_ssa::ir::vector::{Datum, Folded, Half, Lanes, Packed, VectorBin, VectorUn};
use sake_ssa::ir::{Bin, Block, Node, NodeOf, Step, Stop, V128, Value};
use sake_ssa::simplify::simplify;
use sake_ssa::smt::{equivalence, interpreted};
use sake_ssa::x64::{Effect, Input, State, X64};
use sake_x64::{Cpu, Reg, XmmReg};

use super::harness::z3;

mod reference;
use self::reference::{at, cut, glue, seen, half_of, doubles, singles, asked, from_word, to_word, defined, defined_one};

/// ブロックの番地。
const START: u64 = 0x7_0000_1000;

/// 使う値の中身を番号順に並べた列の上での、演算の値。
fn applied(op: Packed, values: &[Datum<u64>]) -> Datum<u64> {
    op.apply(|value| values.get(value.index()).copied()).unwrap()
}

/// 二つの 128 ビットの値 (0・1 番)・一語二つ (2・3 番)・128 ビットの値 (4 番) を使う、全ての演算を一つずつ。並べ替えの番号は無作為。
fn every(rng: &mut Rng) -> Vec<Packed> {
    Packed::every([0, 1, 4].map(|at| V128(Value(at))), [Value(2), Value(3)], core::array::from_fn(|_| rng.byte()), [rng.next(), rng.next()])
}

/// 五つの値: 128 ビット二つ、一語二つ、128 ビット一つ。
fn inputs(rng: &mut Rng) -> [Datum<u64>; 5] {
    let by = if rng.chance() { rng.below(70) } else { rng.next() };
    let one = |rng: &mut Rng| if rng.chance() { vector(rng) } else { floats(rng) };
    [Datum::Vector(one(rng)), Datum::Vector(one(rng)), Datum::Word(rng.next()), Datum::Word(by), Datum::Vector(vector(rng))]
}

/// 演算の値は、欄を整数の列にして書いた定義と同じである。使う値と作る値の種類も、値の種類と合う。
#[test]
fn vector_nodes_mean_what_the_lane_functions_compute() {
    let mut rng = Rng::new(128);
    let bins: sake_ordered::BTreeSet<String> = VectorBin::every().map(|op| format!("{op:?}")).collect();
    assert_eq!((bins.len(), VectorBin::every().count(), VectorUn::every().count()), (86, 86, 50));
    for _ in 0..2_000 {
        nodes_are_defined(&mut rng);
    }
    assert_eq!(Packed::same(Value(7)), Some(Packed::Bin(VectorBin::Or, [V128(Value(7)); 2])));
}

/// 一つの命令で、RAX を `word`、XMM0 を `vector` にし、他のレジスタは一語の `word`・128 ビットの `vector` にするブロック。
fn block(nodes: Vec<NodeOf<X64>>, word: Value, vector: V128) -> Block<X64> {
    let mut nodes = nodes;
    let flags = at(nodes.len());
    nodes.push(Node::Input(Input::Flags));
    let after = State { regs: [word; 16], flags, rip: word, xmm: [vector; 16] };
    let step = Step { first: 0, end: 0, after, atomicity: sake_cpu::inst::Atomicity::Plain, lazy: None };
    Block { start: START, end: START, nodes, effects: Vec::new(), steps: vec![step], stop: Stop::Branch }
}

fn constant(value: Datum<u64>) -> NodeOf<X64> {
    match value {
        Datum::Word(word) => Node::Const(word),
        Datum::Vector(value) => Node::Packed(Packed::Const([u64::try_from(value & u128::from(u64::MAX)).unwrap(), u64::try_from(value >> 64).unwrap()])),
    }
}

/// 値 `last` を結果にするブロック (もう一方の種類の値は定数 0)。
fn resulting(mut nodes: Vec<NodeOf<X64>>, last: Value, kind: sake_ssa::ir::Kind) -> Block<X64> {
    let other = at(nodes.len());
    match kind {
        sake_ssa::ir::Kind::Word => {
            nodes.push(constant(Datum::Vector(0)));
            block(nodes, last, V128(other))
        }
        sake_ssa::ir::Kind::Vector => {
            nodes.push(constant(Datum::Word(0)));
            block(nodes, other, V128(last))
        }
    }
}

/// 問いの式の意味は実行と同じである: 定数の演算と、その値の定数は同値で、1 ビット違う定数は同値でない。
#[test]
fn vector_formulas_mean_what_the_lane_functions_compute() {
    let mut rng = Rng::new(64);
    let (mut queries, mut expected) = (Vec::new(), Vec::new());
    for _ in 0..12 {
        let values = inputs(&mut rng);
        for op in every(&mut rng) {
            let mut nodes: Vec<NodeOf<X64>> = values.map(constant).into();
            nodes.push(Node::Packed(op));
            let result = applied(op, &values);
            let other = match result {
                Datum::Word(word) => Datum::Word(word ^ 1 << rng.below(64)),
                Datum::Vector(value) => Datum::Vector(value ^ 1 << rng.below(128)),
            };
            let computed = resulting(nodes, Value(5), op.kind());
            for (value, answer) in [(result, "unsat"), (other, "sat")] {
                queries.push(interpreted(&equivalence(&computed, &resulting(vec![constant(value)], Value(0), op.kind())).unwrap()));
                expected.push((op, values, answer));
            }
        }
    }
    let answers = z3(&queries);
    assert_eq!(answers.len(), expected.len());
    for (answer, (op, values, expected)) in answers.iter().zip(expected) {
        assert_eq!(answer, expected, "{op:?} {values:x?}");
    }
}

/// 無作為な演算の列。定数は 0 と全てのビットが 1 の値に寄せ、同じ値を二度使いやすくする。
fn random_nodes(rng: &mut Rng) -> (Vec<NodeOf<X64>>, Value, V128) {
    let mut nodes = vec![Node::Input(Input::Reg(Reg::Rax)), Node::Input(Input::Reg(Reg::Rcx)), Node::Input(Input::Xmm(XmmReg::ALL[0])), Node::Input(Input::Xmm(XmmReg::ALL[1]))];
    let (mut words, mut vectors) = (vec![Value(0), Value(1)], vec![Value(2), Value(3)]);
    for _ in 0..8 {
        let (a, b, c) = (rng.pick(&vectors).unwrap(), rng.pick(&vectors).unwrap(), rng.pick(&vectors).unwrap());
        let (x, y) = (rng.pick(&words).unwrap(), rng.pick(&words).unwrap());
        let places = [a, b, x, y, c];
        let node = match rng.below(4) {
            0 => constant(Datum::Vector(rng.pick(&[0, 0, u128::MAX, 1]).unwrap())),
            1 => Node::Packed(rng.pick(&[Packed::Bin(VectorBin::Xor, [V128(a), V128(b)]), Packed::Half(V128(a), Half::Low), Packed::Half(V128(a), Half::High), Packed::Join([x, y])]).unwrap()),
            _ => {
                let all = every(rng);
                Node::Packed(rng.pick(&all).unwrap().map(|value| places[value.index()]))
            }
        };
        let kind = match node {
            Node::Packed(op) => op.kind(),
            Node::Const(_) | Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => panic!("128 ビットの演算だけを作る"),
        };
        match kind {
            sake_ssa::ir::Kind::Word => &mut words,
            sake_ssa::ir::Kind::Vector => &mut vectors,
        }
        .push(at(nodes.len()));
        nodes.push(node);
    }
    (nodes, *words.last().unwrap(), V128(*vectors.last().unwrap()))
}

/// 簡約は 128 ビットの値を変えない: 無作為な演算の列で、簡約の前後の実行の結果が同じで、問いも同値と答える。
#[test]
fn vector_folds_keep_the_value() {
    let mut rng = Rng::new(9);
    let (mut queries, mut shorter) = (Vec::new(), 0u32);
    for round in 0..4_000 {
        let (whole, simple) = folds_keep(&mut rng);
        shorter = shorter.strict_add(u32::from(simple.nodes.len() < whole.nodes.len()));
        if round < 200 {
            queries.push(equivalence(&whole, &simple).unwrap());
        }
    }
    assert!(shorter > 2_000, "簡約が {shorter} 個のブロックしか縮めない");
    assert!(z3(&queries).iter().all(|answer| answer == "unsat"));
    let same = Packed::Bin(VectorBin::Xor, [V128(Value(3)), V128(Value(3))]).fold(|_| None, |_| None);
    assert_eq!(same, Folded::New(Packed::Const([0, 0])));
}

/// 一語の値を 128 ビットの所で、または 128 ビットの値を一語の所で使うブロックは、約束に合わない。
#[test]
fn blocks_that_confuse_words_and_vectors_are_refused() {
    let (word, vector) = (Node::Input(Input::Reg(Reg::Rax)), Node::Input(Input::Xmm(XmmReg::ALL[0])));
    let of = |node: NodeOf<X64>, word_at: u32, vector_at: u32| block(vec![word, vector, node], Value(word_at), V128(Value(vector_at)));
    let zero = Node::Const(0);
    assert!(of(zero, 0, 1).well_formed());
    // 状態の一語の所と 128 ビットの所。
    assert!(!of(zero, 1, 1).well_formed());
    assert!(!of(zero, 0, 0).well_formed());
    // 値の使う所。
    for (node, fine) in [
        (Node::Bin(Bin::Add, Value(0), Value(0)), true),
        (Node::Bin(Bin::Add, Value(0), Value(1)), false),
        (Node::Select(Value(1), Value(0), Value(0)), false),
        (Node::Packed(Packed::Half(V128(Value(1)), Half::Low)), true),
        (Node::Packed(Packed::Half(V128(Value(0)), Half::Low)), false),
        (Node::Packed(Packed::Splat(Lane::B, Value(1))), false),
        (Node::Packed(Packed::Shift(Shift::Left, Lane::W, V128(Value(1)), Value(0))), true),
        (Node::Packed(Packed::Shift(Shift::Left, Lane::W, V128(Value(1)), Value(1))), false),
        (Node::Packed(Packed::Pick(V128(Value(1)), [V128(Value(1)), V128(Value(0))])), false),
    ] {
        assert_eq!(of(node, 0, 1).well_formed(), fine, "{node:?}");
    }
    // 作用の使う所。
    for (effect, fine) in [
        (Effect::StoreVector { addr: Value(0), value: V128(Value(1)) }, true),
        (Effect::StoreVector { addr: Value(0), value: V128(Value(0)) }, false),
        (Effect::StoreVector { addr: Value(1), value: V128(Value(1)) }, false),
        (Effect::LoadVector { addr: Value(1) }, false),
    ] {
        let mut block = of(zero, 0, 1);
        block.effects.push(effect);
        block.steps[0].end = 1;
        assert_eq!(block.well_formed(), fine, "{effect:?}");
    }
}

/// 参照: std の一度丸めの積和。NaN は決まった NaN。
fn fused_by_std(size: Size, [a, b, c]: [u128; 3]) -> u128 {
    let bits = match size {
        Size::Single => 32,
        Size::Double => 64,
    };
    let [a, b, c] = [a, b, c].map(|value| cut(value, bits));
    let sum = |a: i128, b: i128, c: i128| match size {
        Size::Single => {
            let [a, b, c] = [a, b, c].map(|lane| f32::from_bits(u32::try_from(lane).unwrap()));
            let sum = a.mul_add(b, c);
            i128::from(if sum.is_nan() { 0x7FC0_0000 } else { sum.to_bits() })
        }
        Size::Double => {
            let [a, b, c] = [a, b, c].map(|lane| f64::from_bits(u64::try_from(lane).unwrap()));
            let sum = a.mul_add(b, c);
            i128::from(if sum.is_nan() { 0x7FF8_0000_0000_0000 } else { sum.to_bits() })
        }
    };
    glue(&a.iter().zip(&b).zip(&c).map(|((a, b), c)| sum(*a, *b, *c)).collect::<Vec<i128>>(), bits)
}

/// 無作為な値で、全ての演算の値と種類が定義と同じ。
pub(super) fn nodes_are_defined(rng: &mut Rng) {
    let values = inputs(rng);
    let [Datum::Vector(a), Datum::Vector(b), Datum::Word(x), Datum::Word(y), Datum::Vector(c)] = values else { panic!("値の種類の並び") };
    for op in every(rng) {
        let vector = Datum::Vector;
        let expected = match op {
            Packed::Bin(op, _) => vector(defined(op, a, b)),
            Packed::Un(op, _) => vector(defined_one(op, a)),
            Packed::Const([low, high]) => vector(u128::from(high) << 64 | u128::from(low)),
            Packed::Join(_) => vector(u128::from(y) << 64 | u128::from(x)),
            Packed::Splat(lane, _) => vector(glue(&vec![i128::from(x); usize::try_from(128u32.strict_div(lane.bits())).unwrap()], lane.bits())),
            Packed::Shift(shift, lane, _, _) => {
                let (bits, power) = (lane.bits(), 1i128 << y.strict_rem(u64::from(lane.bits())));
                let sign = if shift == Shift::Arithmetic { Sign::Signed } else { Sign::Unsigned };
                let lanes: Vec<i128> = seen(a, bits, sign).into_iter().map(|x| if shift == Shift::Left { x.wrapping_mul(power) } else { x.div_euclid(power) }).collect();
                vector(glue(&lanes, bits))
            }
            Packed::Pick(..) => vector(glue(&cut(b, 1).into_iter().zip(cut(a, 1).into_iter().zip(cut(c, 1))).map(|(mask, (one, zero))| if mask == 1 { one } else { zero }).collect::<Vec<i128>>(), 1)),
            Packed::Shuffle(_, order) => {
                let both: Vec<i128> = cut(a, 8).into_iter().chain(cut(b, 8)).collect();
                vector(glue(&order.map(|at| both[usize::from(at % 32)]), 8))
            }
            Packed::Half(_, half) => Datum::Word(u64::try_from(half_of(&cut(a, 64), half)[0]).unwrap()),
            Packed::FromWord(sign, size, _) => vector(from_word(sign, size, x)),
            Packed::ToWord(sign, size, _) => Datum::Word(to_word(sign, size, a)),
            Packed::Test(order, Size::Single, _) => Datum::Word(u64::from(asked(order, singles(a)[0], singles(b)[0]))),
            Packed::Test(order, Size::Double, _) => Datum::Word(u64::from(asked(order, doubles(a)[0], doubles(b)[0]))),
            Packed::Fused(size, _) => vector(fused_by_std(size, [a, b, c])),
            Packed::Mask(lane, _) => Datum::Word(seen(a, lane.bits(), Sign::Signed).iter().rev().fold(0, |mask, x| mask << 1 | u64::from(*x < 0))),
        };
        assert_eq!(applied(op, &values), expected, "{op:?} {values:x?}");
        let kind = |value: Datum<u64>| match value {
            Datum::Word(_) => sake_ssa::ir::Kind::Word,
            Datum::Vector(_) => sake_ssa::ir::Kind::Vector,
        };
        assert_eq!(op.kind(), kind(expected), "{op:?}");
        for (index, value) in op.operands().into_iter().flatten().enumerate() {
            assert_eq!(op.operand(index), kind(values[value.index()]), "{op:?} {index}");
        }
    }
}

/// 無作為な演算の列と、簡約したもの。どちらの実行の結果も同じ。
pub(super) fn folds_keep(rng: &mut Rng) -> (Block<X64>, Block<X64>) {
    let (nodes, word, value) = random_nodes(rng);
    let whole = block(nodes, word, value);
    assert!(whole.well_formed(), "{whole:?}");
    let simple = simplify(&whole);
    assert!(simple.well_formed(), "{simple:?}");
    let mut cpu = Cpu::new(START);
    cpu.set_reg(Reg::Rax, rng.next());
    cpu.set_reg(Reg::Rcx, rng.below(70));
    cpu.set_xmm(XmmReg::ALL[0], vector(rng));
    cpu.set_xmm(XmmReg::ALL[1], vector(rng));
    let run = |block: &Block<X64>| eval_watched(block, &cpu, &mut sake_harness::Flat { base: 0, read_only: 0, bytes: Vec::new() }, |_| false).unwrap().cpu;
    assert_eq!(run(&whole), run(&simple), "{whole:?}\n{simple:?}");
    (whole, simple)
}
