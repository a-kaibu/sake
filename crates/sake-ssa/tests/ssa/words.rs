//! 一語の演算と簡約の検証: 32 ビットと 64 ビットの CPU の、手で組んだ値だけのブロックで、演算の値が整数の定義と、z3 の問いの
//! 式の意味が実行と同じで、定数で割る割り算などの書き換えの前後が同値である。

use sake_ssa::ir::{Bin, Block, Node, NodeOf, Step, Stop, Un, V128, Value, Wide};
use sake_ssa::isa::{Isa, Statepoint, Word, X86};
use sake_ssa::simplify::{simplify, unsigned_magic};
use sake_ssa::smt::{equivalence, linear_equivalence};
use sake_ssa::x64::X64;

use super::harness::{CODE, Rng, z3};
use super::smt::{all_equivalent, all_unsat};

/// 値だけのブロックを手で組める CPU の種類。
pub(super) trait Probe: Isa {
    /// 二つの入口のレジスタ。
    const FIRST: Self::Input;
    const SECOND: Self::Input;
    /// 入口のフラグ (64 ビットの CPU でもフラグは 32 ビットなので、計算した値は入れられない)。
    const FLAGS: Self::Input;

    /// 全ての一語のレジスタと次の命令の番地が `value`、フラグが `flags` の状態。128 ビットのレジスタの値は `nodes` に足す。
    fn state(nodes: &mut Vec<NodeOf<Self>>, value: Value, flags: Value) -> Self::State;

    /// 一つ目のレジスタが `first` の状態からブロックを動かした後の、一つ目のレジスタ。
    fn run(block: &Block<Self>, first: Self::Word) -> Self::Word;
}

impl Probe for X86 {
    const FIRST: sake_ssa::ir::Input = sake_ssa::ir::Input::Reg(sake_cpu::Reg::Eax);
    const SECOND: sake_ssa::ir::Input = sake_ssa::ir::Input::Reg(sake_cpu::Reg::Ecx);
    const FLAGS: sake_ssa::ir::Input = sake_ssa::ir::Input::Flags;

    fn state(_nodes: &mut Vec<Node>, value: Value, flags: Value) -> sake_ssa::ir::State {
        sake_ssa::ir::State { regs: [value; 8], flags, eip: value }
    }

    fn run(block: &Block, first: u32) -> u32 {
        let mut cpu = sake_cpu::Cpu::new(CODE);
        cpu.set_reg(sake_cpu::Reg::Eax, first);
        sake_ssa::eval::eval(block, &cpu, &mut sake_harness::Code { base: CODE, bytes: &[] }).unwrap().cpu.reg(sake_cpu::Reg::Eax)
    }
}

impl Probe for X64 {
    const FIRST: sake_ssa::x64::Input = sake_ssa::x64::Input::Reg(sake_x64::Reg::Rax);
    const SECOND: sake_ssa::x64::Input = sake_ssa::x64::Input::Reg(sake_x64::Reg::Rcx);
    const FLAGS: sake_ssa::x64::Input = sake_ssa::x64::Input::Flags;

    fn state(nodes: &mut Vec<NodeOf<X64>>, value: Value, flags: Value) -> sake_ssa::x64::State {
        let xmm = V128(Value(u32::try_from(nodes.len()).unwrap()));
        nodes.push(Node::Input(sake_ssa::x64::Input::Xmm(sake_x64::XmmReg::ALL[0])));
        sake_ssa::x64::State { regs: [value; 16], flags, rip: value, xmm: [xmm; 16] }
    }

    fn run(block: &Block<X64>, first: u64) -> u64 {
        let mut cpu = sake_x64::Cpu::new(u64::from(CODE));
        cpu.set_reg(sake_x64::Reg::Rax, first);
        let mut nowhere = sake_harness::Flat { base: 0, read_only: 0, bytes: Vec::new() };
        sake_ssa::eval::wide::eval_watched(block, &cpu, &mut nowhere, |_| false).unwrap().cpu.reg(sake_x64::Reg::Rax)
    }
}

/// 一語のビットの数と、0・1・最上位のビット。
fn marks<W: Word>() -> (u32, [W; 3]) {
    (W::BITS, [W::from(0), W::from(1), W::from(1).wrapping_shl(W::BITS.strict_sub(1))])
}

/// 無作為な一語。
fn word<W: Word>(rng: &mut Rng) -> W {
    W::truncate(u128::from(rng.next()))
}

/// 小さい数の一語。
fn small<W: Word>(rng: &mut Rng, below: u32) -> W {
    W::from(u32::try_from(rng.below(u64::from(below))).unwrap())
}

/// 一つの命令で、全てのレジスタと次の命令の番地を値 `value` にするブロック。
fn constant_block<M: Probe>(mut nodes: Vec<NodeOf<M>>, value: Value) -> Block<M> {
    let flags = Value(u32::try_from(nodes.len()).unwrap());
    nodes.push(Node::Input(M::FLAGS));
    let after = M::state(&mut nodes, value, flags);
    let step = Step { first: 0, end: 0, after, atomicity: sake_cpu::inst::Atomicity::Plain, lazy: None };
    Block { start: M::Word::from(CODE), end: M::Word::from(CODE), nodes, effects: Vec::new(), steps: vec![step], stop: Stop::Branch }
}

/// 整数の定義で書いた、一語の二項演算の値。
fn defined<W: Word>(op: Bin, a: W, b: W) -> u128 {
    let modulus = 1i128 << W::BITS;
    let (x, y) = (a.into().cast_signed(), b.into().cast_signed());
    let signed = |x: i128| if x >= modulus / 2 { x.strict_sub(modulus) } else { x };
    let power = 1i128 << y.rem_euclid(i128::from(W::BITS));
    let bitwise = |of: fn(bool, bool) -> bool| (0..W::BITS).filter(|at| of(x >> at & 1 == 1, y >> at & 1 == 1)).map(|at| 1i128 << at).sum();
    let value: i128 = match op {
        Bin::Add => x.strict_add(y),
        Bin::Sub => x.strict_sub(y),
        // 二語の積は符号つきの 128 ビットを越えることがあるので、符号なしで掛ける。
        Bin::Mul => return x.cast_unsigned().strict_mul(y.cast_unsigned()).strict_rem(modulus.cast_unsigned()),
        Bin::MulHighU => return x.cast_unsigned().strict_mul(y.cast_unsigned()).strict_div(modulus.cast_unsigned()),
        Bin::MulHigh => signed(x).strict_mul(signed(y)).div_euclid(modulus),
        Bin::And => bitwise(|x, y| x && y),
        Bin::Or => bitwise(|x, y| x || y),
        Bin::Xor => bitwise(|x, y| x != y),
        Bin::Shl => return x.cast_unsigned().strict_mul(power.cast_unsigned()).strict_rem(modulus.cast_unsigned()),
        Bin::Shr => x.strict_div(power),
        Bin::Sar => signed(x).div_euclid(power),
        Bin::Eq => i128::from(x == y),
        Bin::Ult => i128::from(x < y),
        Bin::Slt => i128::from(signed(x) < signed(y)),
    };
    value.rem_euclid(modulus).cast_unsigned()
}

/// 境界に寄せた一語。
fn edge<W: Word>(rng: &mut Rng) -> W {
    let bit = W::from(1).wrapping_shl(rng.word());
    match rng.below(6) {
        0 => W::from(0),
        1 => W::MAX,
        2 => bit,
        3 => bit.wrapping_sub(W::from(1)),
        4 => small(rng, 200),
        _ => word(rng),
    }
}

fn operations_are_defined<W: Word>() {
    let mut rng = Rng::new(1);
    for _ in 0..20_000 {
        operations_hold::<W>(&mut rng);
    }
}

/// 一語の演算の値は、どちらの幅でも、128 ビットの整数で書いた定義と同じである。
#[test]
fn word_operations_mean_what_their_wide_forms_compute() {
    operations_are_defined::<u32>();
    operations_are_defined::<u64>();
}

/// 定数を計算するブロック `computed` が値 `result` の定数と同値で (`unsat`)、1 違う定数とは同値でない (`sat`)
/// ことを問う二つの問いと、その答え (名前 `label`) を足す。
fn ask_constant<M: Probe>(queries: &mut Vec<String>, expected: &mut Vec<String>, computed: &Block<M>, result: M::Word, label: &str) {
    for (value, answer) in [(result, "unsat"), (result.wrapping_add(M::Word::from(1)), "sat")] {
        queries.push(equivalence(computed, &constant_block(vec![Node::Const(value)], Value(0))).unwrap());
        expected.push(format!("{label} = {value:#x}: {answer}"));
    }
}

fn operations_are_asked_right<M: Probe>() {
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
fn smt_operations_mean_what_eval_computes() {
    operations_are_asked_right::<X86>();
    operations_are_asked_right::<X64>();
}

fn undone_shifts_disappear<M: Probe>() {
    let mut rng = Rng::new(7);
    let mut pairs = Vec::new();
    let (first, second) = (Node::Input(M::FIRST), Node::Input(M::SECOND));
    let (bits, one): (u32, M::Word) = (M::Word::BITS, M::Word::from(1));
    for round in 0..bits.strict_mul(2) {
        let c = u32::try_from(rng.below(u64::from(bits))).unwrap();
        // 上に 0 が c - 1・c・c + 1 個並ぶ値 (溢れる境目の両側)。
        let zeros = match round % 3 {
            0 => c.saturating_sub(1),
            1 => c,
            _ => c.strict_add(1).min(bits.strict_sub(1)),
        };
        let m = (word::<M::Word>(&mut rng) | one.wrapping_shl(bits.strict_sub(1))).wrapping_shr(zeros) | one;
        let fits = m.leading_zeros() >= c;
        // (first & m) << c >> c
        let back = constant_block::<M>(
            vec![first, Node::Const(m), Node::Bin(Bin::And, Value(0), Value(1)), Node::Const(M::Word::from(c)), Node::Bin(Bin::Shl, Value(2), Value(3)), Node::Bin(Bin::Shr, Value(4), Value(3))],
            Value(5),
        );
        // フラグの合成と同じ形: first の c 番目のビットを second の最下位ビットで置き換え、それを右シフトで読む。
        let field = constant_block::<M>(
            vec![
                first,
                second,
                Node::Const(one),
                Node::Bin(Bin::And, Value(1), Value(2)),
                Node::Const(M::Word::from(c)),
                Node::Bin(Bin::Shl, Value(3), Value(4)),
                Node::Const(!one.wrapping_shl(c)),
                Node::Bin(Bin::And, Value(0), Value(6)),
                Node::Bin(Bin::Or, Value(7), Value(5)),
                Node::Bin(Bin::Shr, Value(8), Value(4)),
                Node::Bin(Bin::And, Value(9), Value(2)),
            ],
            Value(10),
        );
        for (name, block, gone) in [("戻すシフト", back, fits), ("欄の読み出し", field, true)] {
            let simple = simplify(&block);
            let shifts = simple.nodes.iter().filter(|node| matches!(node, Node::Bin(Bin::Shl | Bin::Shr, ..))).count();
            assert_eq!(shifts == 0, gone, "{name} {round}: c={c} m={m:#x} {:?}", simple.nodes);
            pairs.push((format!("{name} {round} c={c} m={m:#x}"), block, simple));
        }
    }
    all_equivalent(&pairs);
}

/// 右シフトの簡約: `(y << c) >> c` は `y` が左へ溢れないときだけ `y` に、`((x & !b) | (y << c)) >> c & k` は
/// `y` の側だけに縮む。溢れる場合も含めて簡約の前後は同値で、溢れないときはシフトが残らない。
#[test]
fn shifts_undone_by_a_right_shift_disappear_only_when_nothing_overflows() {
    undone_shifts_disappear::<X86>();
    undone_shifts_disappear::<X64>();
}

fn negated_signs_are_shifts<M: Probe>() {
    let mut pairs = Vec::new();
    let bits = M::Word::BITS;
    for (shift, masked) in [(bits.strict_sub(1), true), (bits.strict_sub(1), false), (bits.strict_mul(2).strict_sub(1), false), (bits.strict_sub(2), false), (bits.strict_sub(2), true)] {
        let constant = |k: u32| Node::Const(M::Word::from(k));
        let mut nodes = vec![Node::Input(M::FIRST), constant(shift), Node::Bin(Bin::Shr, Value(0), Value(1)), constant(1), Node::Bin(Bin::And, Value(2), Value(3)), constant(0)];
        let sign = if masked { Value(4) } else { Value(2) };
        nodes.push(Node::Bin(Bin::Sub, Value(5), sign));
        let block = constant_block::<M>(nodes, Value(6));
        let simple = simplify(&block);
        let sar = simple.nodes.iter().any(|node| matches!(node, Node::Bin(Bin::Sar, ..)));
        assert_eq!(sar, shift.strict_rem(bits) == bits.strict_sub(1), "{shift} {masked}: {:?}", simple.nodes);
        pairs.push((format!("{shift} {masked}"), block, simple));
    }
    all_equivalent(&pairs);
}

/// CDQ の形 `0 - ((x >> 31) & 1)` (と `0 - (x >> 31)`) は、簡約で `x` の 31 の算術シフトになり、前後は同値 (64 ビットなら
/// 63)。最上位のビットでない量の論理シフトは置き換えない。
#[test]
fn a_negated_sign_bit_is_an_arithmetic_shift() {
    negated_signs_are_shifts::<X86>();
    negated_signs_are_shifts::<X64>();
}

/// 定数で割る、被除数が一語に収まる割り算 (符号なしは上位 0、符号つきは上位が下位の符号の続き) を `op` で問う
/// ブロック: 入口の一つ目のレジスタを被除数にする。
fn narrow_division<M: Probe>(op: Wide, divisor: M::Word) -> Block<M> {
    let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
    let hi = if signed { Node::Bin(Bin::Sar, Value(0), Value(1)) } else { Node::Const(M::Word::from(0)) };
    let most = Node::Const(M::Word::from(M::Word::BITS.strict_sub(1)));
    constant_block(vec![Node::Input(M::FIRST), most, hi, Node::Const(divisor), Node::Wide(op, Value(2), Value(0), Value(3))], Value(4))
}

/// 商のブロック `block` (statepoint の値が商、入口の一つ目のレジスタが被除数) に、余り `被除数 - 商 × divisor` を足したブロック。
fn then_remainder<M: Probe>(mut block: Block<M>, divisor: M::Word) -> Block<M> {
    let n = Value(u32::try_from(block.nodes.iter().position(|node| *node == Node::Input(M::FIRST)).unwrap()).unwrap());
    let quotient = block.steps[0].after.values().next().unwrap();
    let at = u32::try_from(block.nodes.len()).unwrap();
    block.nodes.extend([Node::Const(divisor), Node::Bin(Bin::Mul, quotient, Value(at)), Node::Bin(Bin::Sub, n, Value(at.strict_add(1)))]);
    block.steps[0].after = block.steps[0].after.map(|value| if value == quotient { Value(at.strict_add(2)) } else { value });
    block
}

/// 符号なしで `divisor` (2 の冪でない 3 以上の値) で割るブロックと、それを置き換えた、掛ける数だけを 1 ずらした誤ったブロック。
fn wrong_multiplier<M: Probe>(divisor: M::Word) -> [Block<M>; 2] {
    let block = narrow_division::<M>(Wide::DivU, divisor);
    let mut wrong = simplify(&block);
    let multiplier = unsigned_magic(divisor).unwrap().multiplier;
    let at = wrong.nodes.iter().position(|node| *node == Node::Const(multiplier)).unwrap();
    wrong.nodes[at] = Node::Const(multiplier.wrapping_sub(M::Word::from(1)));
    [block, wrong]
}

/// 符号なしの除数 `divisor` の「掛ける数」の式は、被除数 `n` の割り算と同じ値になる (2 の冪と 3 より小さい除数には無い)。
pub(super) fn multiplier_divides<W: Word>(n: W, divisor: W) {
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
pub(super) fn division_query<M: Probe>(op: Wide, divisor: M::Word) -> String {
    let block = narrow_division::<M>(if divisor == M::Word::MAX { Wide::DivU } else { op }, divisor);
    linear_equivalence(&block, &simplify(&block)).unwrap()
}

fn divisions_become_multiplications<M: Probe>() {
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
fn constant_divisions_become_multiplications() {
    divisions_become_multiplications::<X86>();
}

/// 64 ビットの割り算でも同じ。
#[test]
fn constant_divisions_of_64_bits_become_multiplications() {
    divisions_become_multiplications::<X64>();
}

/// 境界に寄せた値で、全ての演算の値が定義と同じ。
pub(super) fn operations_hold<W: Word>(rng: &mut Rng) {
    let (a, b, d): (W, W, W) = (edge(rng), edge(rng), edge(rng));
    assert_eq!(u128::from(a.long()), a.into());
    for op in Bin::ALL {
        assert_eq!(op.apply(a, b).into(), defined(op, a, b), "{op:?} {a:#x} {b:#x}");
    }
    let bits: Vec<bool> = (0..W::BITS).map(|at| Into::<u128>::into(a) >> at & 1 == 1).collect();
    let below = bits.iter().take_while(|bit| !**bit).count();
    let above = bits.iter().rev().take_while(|bit| !**bit).count();
    assert_eq!(Un::Ctz.apply(a).into(), u128::try_from(below).unwrap(), "{a:#x}");
    assert_eq!(Un::Clz.apply(a).into(), u128::try_from(above).unwrap(), "{a:#x}");
    // 割り算: 被除数 = 商 × 除数 + 余り、余りの絶対値は除数より小さく、符号つきの余りは被除数と同じ符号。
    let n = Into::<u128>::into(a) << W::BITS | b.into();
    let (q, r) = (Wide::DivU.apply(a, b, d), Wide::RemU.apply(a, b, d));
    let over = Wide::OverU.apply(a, b, d) != W::from(0);
    assert_eq!(over, d != W::from(0) && a >= d, "{a:#x}:{b:#x} / {d:#x}");
    if over || d == W::from(0) {
        assert_eq!((q, r), (W::from(0), W::from(0)), "{a:#x}:{b:#x} / {d:#x}");
    } else {
        assert!(r < d && q.into().strict_mul(d.into()).strict_add(r.into()) == n, "{a:#x}:{b:#x} / {d:#x}");
    }
    let unused = 128u32.strict_sub(W::BITS.strict_mul(2));
    let n = (n << unused).cast_signed() >> unused;
    let (q, r) = (Wide::DivS.apply(a, b, d).signed(), Wide::RemS.apply(a, b, d).signed());
    let over = Wide::OverS.apply(a, b, d) != W::from(0);
    let most = W::MAX.wrapping_shr(1).signed();
    let fits = |q: i128| (!most..=most).contains(&q);
    assert_eq!(over, d != W::from(0) && !n.checked_div(d.signed()).is_some_and(fits), "{a:#x}:{b:#x} / {d:#x}");
    if over || d == W::from(0) {
        assert_eq!((q, r), (0, 0), "{a:#x}:{b:#x} / {d:#x}");
    } else {
        assert!(r.abs() < d.signed().abs() && q.strict_mul(d.signed()).strict_add(r) == n && (r == 0 || (r < 0) == (n < 0)), "{a:#x}:{b:#x} / {d:#x}");
    }
}
