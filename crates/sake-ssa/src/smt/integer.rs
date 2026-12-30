//! 整数の算術 (QF_LIA) で書く問い: 定数を掛ける・定数で割る・定数だけずらす式だけのブロックを、一語の値を
//! `[0, 2^一語のビット数)` の整数として書く。
//!
//! ビット列の問い ([`super::equivalence`]) は、二語の割り算と定数を掛ける積を比べる問い (定数で割る割り算の
//! 掛け算への置き換え) をビットへ展開して解くので、一つの除数で数分かかっても答えない。定数を掛ける・定数で
//! 割るだけなら整数の線形算術で、ソルバは一瞬で答える。変数どうしを掛ける・ビットごとの演算・変数の量の
//! シフトは線形でないので問いにしない。

use alloc::string::String;

use sake_num::{Absent, OrAbsent as _};
use crate::ir::{Bin, Block, Kind, LazyKind, Node, NodeOf, Value, Wide};
use crate::isa::{Entry, FlagRecipe, Isa, LazyFlags, Statepoint, Word, amount};

use super::{Shape, comparable};

/// 問いの終わり。z3 の既定の整数の手順 (qflia) は、定数で割る式の余りを比べる問いで 10 秒を超える。
/// 単体法の算術の解き方 (arith.solver 2) なら 0.1 秒で答える。
const CHECK: &str = "(check-sat-using (then simplify (using-params smt :arith.solver 2)))\n";

/// 2 の一語のビット数乗。
///
/// # 契約
/// - 後: 2 の W::BITS 乗 @test(constant_divisions_become_multiplications)
const fn modulus<W: Word>() -> i128 {
    1i128.wrapping_shl(W::BITS)
}

/// 整数の問いにできないブロック。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linear {
    /// 形が違う ([`Shape`])。
    Shape(Shape),
    /// 作用 (読み書き・例外) がある。
    Effects,
    /// 線形でない値 (変数どうしの積、ビットごとの演算、変数の量のシフト、定数でない除数) がある。
    NonLinear(Value),
}

/// 値の取りうる範囲 (両端を含む)。
type Range = (i128, i128);

/// 値 `k` を符号なしの整数にしたもの。
fn unsigned<W: Word>(k: W) -> i128 {
    let k: u128 = k.into();
    k.cast_signed()
}

/// 一語の値の範囲。
const fn word<W: Word>() -> Range {
    (0, modulus::<W>().saturating_sub(1))
}

/// 範囲 `range` の整数の式 `x` を 2 の一語のビット数乗で割った余り。一度だけ回り込む範囲なら `ite` で書く (`mod` は問いの
/// 変数を増やし、ソルバが遅くなる)。
fn wrap<W: Word>(x: &str, range: Range) -> (String, Range) {
    let modulus = modulus::<W>();
    match range {
        (lo, hi) if lo >= 0 && hi < modulus => (String::from(x), range),
        (lo, hi) if lo >= modulus.saturating_neg() && hi < modulus => (alloc::format!("(let ((x {x})) (ite (< x 0) (+ x {modulus}) x))"), word::<W>()),
        (lo, hi) if lo >= 0 && hi < modulus.saturating_mul(2) => (alloc::format!("(let ((x {x})) (ite (>= x {modulus}) (- x {modulus}) x))"), word::<W>()),
        _ => (alloc::format!("(mod {x} {modulus})"), word::<W>()),
    }
}

/// 値 `node` の整数の式 (一語の範囲) とその範囲。値の名前は `prefix` + 番号、値ごとの範囲は `ranges`。
///
/// # 契約
/// - 前: `ranges` はブロックの `node` より前の値の範囲 @caller
/// - 拒む: 線形でない値なら `None` (変数どうしの積・上位の積、ビットごとの演算、ずらす量が定数でないシフト、除数が定数でない割り算、読み出しの値)
/// - 後: 値 `node` を 一語の範囲 の整数とした式 (Bin::apply・Wide::apply と同じ値) と、値の範囲 @test(constant_divisions_become_multiplications)
fn expr<M: Isa>(prefix: char, block: &Block<M>, ranges: &[Range], node: NodeOf<M>) -> Option<(String, Range)> {
    let (modulus, word) = (modulus::<M::Word>(), word::<M::Word>());
    let half = modulus.wrapping_shr(1);
    let name = |value: Value| alloc::format!("{prefix}{}", value.0);
    let range = |value: Value| ranges.get(value.index()).copied().absent(Absent::PastEnd, word);
    let constant = |value: Value| match block.node(value)? {
        Node::Const(k) => Some(k),
        Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => None,
    };
    let signed = |x: &str| alloc::format!("(ite (>= {x} {half}) (- {x} {modulus}) {x})");
    Some(match node {
        Node::Const(k) => (alloc::format!("{}", unsigned(k)), (unsigned(k), unsigned(k))),
        Node::Input(input) => (input.name(), word),
        Node::Load(_) | Node::Un(..) | Node::Packed(_) => return None,
        Node::Select(c, a, b) => (alloc::format!("(ite (distinct {} 0) {} {})", name(c), name(a), name(b)), (range(a).0.min(range(b).0), range(a).1.max(range(b).1))),
        Node::Bin(op, a, b) => {
            let (ra, rb) = (range(a), range(b));
            // 掛ける・ずらす相手の定数 (可換な積は左の定数も)。
            let (x, rx, k) = match (constant(b), op.commutes()) {
                (None, true) => (name(b), rb, constant(a)),
                (k, _) => (name(a), ra, k),
            };
            match op {
                Bin::Add => wrap::<M::Word>(&alloc::format!("(+ {} {})", name(a), name(b)), (ra.0.saturating_add(rb.0), ra.1.saturating_add(rb.1))),
                Bin::Sub => wrap::<M::Word>(&alloc::format!("(- {} {})", name(a), name(b)), (ra.0.saturating_sub(rb.1), ra.1.saturating_sub(rb.0))),
                Bin::Eq => (alloc::format!("(ite (= {} {}) 1 0)", name(a), name(b)), (0, 1)),
                Bin::Ult => (alloc::format!("(ite (< {} {}) 1 0)", name(a), name(b)), (0, 1)),
                Bin::Slt => (alloc::format!("(ite (< {} {}) 1 0)", signed(&name(a)), signed(&name(b))), (0, 1)),
                Bin::Mul => {
                    let k = unsigned(k?);
                    wrap::<M::Word>(&alloc::format!("(* {x} {k})"), (rx.0.saturating_mul(k), rx.1.saturating_mul(k)))
                }
                Bin::MulHighU => {
                    let k = unsigned(k?);
                    (alloc::format!("(div (* {x} {k}) {modulus})"), rx.1.checked_mul(k).map(|most| (0, most.wrapping_shr(M::Word::BITS))).absent(Absent::OutOfRange, word))
                }
                Bin::MulHigh => wrap::<M::Word>(&alloc::format!("(div (* {} {}) {modulus})", signed(&x), k?.signed()), (half.saturating_neg(), half.saturating_sub(1))),
                Bin::Shl => {
                    let shift = amount::<M::Word>(k?);
                    wrap::<M::Word>(&alloc::format!("(* {x} {})", 1u128.wrapping_shl(shift)), (rx.0.saturating_mul(1i128.wrapping_shl(shift)), rx.1.saturating_mul(1i128.wrapping_shl(shift))))
                }
                Bin::Shr => {
                    let shift = amount::<M::Word>(k?);
                    // 範囲は一語の中なので、符号なしの値を下へ丸めて割る。
                    (alloc::format!("(div {x} {})", 1u128.wrapping_shl(shift)), (rx.0.wrapping_shr(shift), rx.1.wrapping_shr(shift)))
                }
                // 算術シフトは符号つきの値を下へ丸めて割る。
                Bin::Sar => wrap::<M::Word>(&alloc::format!("(div {} {})", signed(&x), 1u128.wrapping_shl(amount::<M::Word>(k?))), (half.saturating_neg(), half.saturating_sub(1))),
                Bin::And | Bin::Or | Bin::Xor => return None,
            }
        }
        Node::Wide(op, hi, lo, divisor) => {
            // 上位が 0 か下位の符号の続きなら、被除数は下位の値 (符号なしか符号つき) そのもの。
            let extends = matches!(block.node(hi), Some(Node::Bin(Bin::Sar, x, k)) if x == lo && constant(k).is_some_and(|k| amount::<M::Word>(k) == M::Word::BITS.wrapping_sub(1)));
            let n = match (constant(hi).map(unsigned), extends) {
                (Some(0), _) => name(lo),
                (_, true) => signed(&name(lo)),
                (Some(_) | None, false) => {
                    let high = if matches!(op, Wide::DivS | Wide::RemS | Wide::OverS) { signed(&name(hi)) } else { name(hi) };
                    alloc::format!("(+ (* {high} {modulus}) {})", name(lo))
                }
            };
            (wide(op, &n, constant(divisor)?), word)
        }
    })
}

/// 被除数 `n` (二語の整数の式) を定数 `d` で割る演算 `op` の整数の式 (Wide::apply と同じ: #DE になる入力の商と余りは
/// 0、溢れは 1)。
fn wide<W: Word>(op: Wide, n: &str, d: W) -> String {
    let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
    if d == W::from(0) {
        return String::from("0");
    }
    let modulus = modulus::<W>();
    let half = modulus.wrapping_shr(1);
    let (q, low, high, divisor) = if signed {
        let divisor = d.signed();
        let ad = divisor.unsigned_abs();
        // 0 の方向へ丸める: |n| / |d| を下へ丸め、符号を付け直す。
        let magnitude = alloc::format!("(div (ite (>= {n} 0) {n} (- {n})) {ad})");
        let q = if divisor < 0 { alloc::format!("(ite (>= {n} 0) (- {magnitude}) {magnitude})") } else { alloc::format!("(ite (>= {n} 0) {magnitude} (- {magnitude}))") };
        (q, half.wrapping_neg(), half, divisor)
    } else {
        (alloc::format!("(div {n} {})", unsigned(d)), 0, modulus, unsigned(d))
    };
    let over = alloc::format!("(or (< {q} {low}) (>= {q} {high}))");
    match op {
        // 収まる商は [-2^(一語 - 1), 2^一語) の中、余りの絶対値は除数より小さいので、どちらも一度だけ回り込む。
        Wide::DivU | Wide::DivS => alloc::format!("(ite {over} 0 {})", wrap::<W>(&q, (half.wrapping_neg(), modulus.wrapping_sub(1))).0),
        Wide::RemU | Wide::RemS => alloc::format!("(ite {over} 0 {})", wrap::<W>(&alloc::format!("(- {n} (* {q} {divisor}))"), (modulus.wrapping_sub(1).wrapping_neg(), modulus.wrapping_sub(1))).0),
        Wide::OverU | Wide::OverS => alloc::format!("(ite {over} 1 0)"),
    }
}

/// ブロックの値の定義。名前は `prefix` と値の番号。
///
/// # 契約
/// - 拒む: 線形でない値があれば `Linear::NonLinear`
/// - 後: 全ての値の整数の式の定義 @test(constant_divisions_become_multiplications)
fn definitions<M: Isa>(prefix: char, block: &Block<M>) -> Result<String, Linear> {
    let mut out = String::new();
    let mut ranges = alloc::vec::Vec::with_capacity(block.nodes.len());
    for (at, node) in (0u32..).zip(&block.nodes) {
        let (value, range) = expr(prefix, block, &ranges, *node).ok_or(Linear::NonLinear(Value(at)))?;
        ranges.push(range);
        out.push_str(&alloc::format!("(define-fun {prefix}{at} () Int {value})\n"));
    }
    Ok(out)
}

/// 作用の無い二つのブロックの statepoint の値が違う場合があるかの、整数の算術の問い。ソルバが `unsat` と答えれば
/// 同値。
///
/// # Errors
///
/// 形が違うか、作用があるか、線形でない値があれば [`Linear`]。
///
/// # 契約
/// - 拒む: 形が違えば `Linear::Shape`、作用があれば `Linear::Effects`、線形でない値があれば `Linear::NonLinear`
/// - 後: 入口の状態を 一語の範囲 の整数とし、どこかの statepoint の値が違う場合があるかの QF_LIA の問い。ソルバが unsat と答えれば同値 @test(constant_divisions_become_multiplications)
pub fn linear_equivalence<M: Isa>(a: &Block<M>, b: &Block<M>) -> Result<String, Linear> {
    comparable(a, b).map_err(Linear::Shape)?;
    if !a.effects.is_empty() || !b.effects.is_empty() {
        return Err(Linear::Effects);
    }
    // 遅延したシフトの回数は変数で、変数の量のシフトは線形でないので問いにしない (ビット列の問いが確かめる)。
    for step in a.steps.iter().chain(&b.steps) {
        if let Some(lazy) = step.lazy {
            let kind = match lazy.op.recipe() {
                FlagRecipe::X86(kind, _) | FlagRecipe::Arm64(kind, _) => kind,
            };
            if matches!(kind, LazyKind::Shl | LazyKind::Shr | LazyKind::Sar) {
                return Err(Linear::NonLinear(lazy.a));
            }
        }
    }
    let mut out = String::from("(set-logic QF_LIA)\n");
    for input in M::Input::all() {
        let name = input.name();
        // 128 ビットの入口は、どの式も使わない値 (Packed は線形でない)。等しいかだけを比べる。
        let modulus = match input.kind() {
            Kind::Word => alloc::format!("{}", modulus::<M::Word>()),
            Kind::Vector => String::from("340282366920938463463374607431768211456"),
        };
        out.push_str(&alloc::format!("(declare-const {name} Int)\n(assert (and (<= 0 {name}) (< {name} {modulus})))\n"));
    }
    for (prefix, block) in [('a', a), ('b', b)] {
        out.push_str(&definitions(prefix, block)?);
    }
    out.push_str("(assert (or false");
    for (x, y) in a.steps.iter().zip(&b.steps) {
        for (at, (xv, yv)) in x.after.values().zip(y.after.values()).enumerate() {
            if at == M::State::FLAG_INDEX && (x.lazy.is_some() || y.lazy.is_some()) {
                let different = super::flags::difference(x, y, super::flags::Form::Integers);
                out.push_str(&alloc::format!("\n  {different}"));
            } else {
                out.push_str(&alloc::format!("\n  (distinct a{} b{})", xv.0, yv.0));
            }
        }
    }
    out.push_str("))\n");
    out.push_str(CHECK);
    Ok(out)
}
