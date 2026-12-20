//! 整数の算術 (QF_LIA) で書く問い: 定数を掛ける・定数で割る・定数だけずらす式だけのブロックを、32 ビットの値を
//! `[0, 2^32)` の整数として書く。
//!
//! ビット列の問い ([`super::equivalence`]) は、64 ビットの割り算と定数を掛ける積を比べる問い (定数で割る割り算の
//! 掛け算への置き換え) をビットへ展開して解くので、一つの除数で数分かかっても答えない。定数を掛ける・定数で
//! 割るだけなら整数の線形算術で、ソルバは一瞬で答える。変数どうしを掛ける・ビットごとの演算・変数の量の
//! シフトは線形でないので問いにしない。

use alloc::string::String;

use sake_cpu::Reg;

use crate::ir::{Bin, Block, Input, Node, Value, Wide};

use super::{Shape, comparable, input_name};

/// 問いの終わり。z3 の既定の整数の手順 (qflia) は、定数で割る式の余りを比べる問いで 10 秒を超える。
/// 単体法の算術の解き方 (arith.solver 2) なら 0.1 秒で答える。
const CHECK: &str = "(check-sat-using (then simplify (using-params smt :arith.solver 2)))\n";

/// 2^32。
const MODULUS: &str = "4294967296";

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

/// 32 ビットの値の範囲。
const WORD: Range = (0, 0xFFFF_FFFF);

/// 範囲 `range` の整数の式 `x` を 2^32 で割った余り。一度だけ回り込む範囲なら `ite` で書く (`mod` は問いの
/// 変数を増やし、ソルバが遅くなる)。
///
/// # 契約
/// - 前: `x` の値は `range` の中 @caller
/// - 後: `x mod 2^32` の式と、その範囲 (回り込まなければ `range` のまま)
fn wrap(x: &str, range: Range) -> (String, Range) {
    let modulus = 1i128 << 32;
    match range {
        (lo, hi) if lo >= 0 && hi < modulus => (String::from(x), range),
        (lo, hi) if lo >= modulus.saturating_neg() && hi < modulus => (alloc::format!("(let ((x {x})) (ite (< x 0) (+ x {MODULUS}) x))"), WORD),
        (lo, hi) if lo >= 0 && hi < modulus.saturating_mul(2) => (alloc::format!("(let ((x {x})) (ite (>= x {MODULUS}) (- x {MODULUS}) x))"), WORD),
        _ => (alloc::format!("(mod {x} {MODULUS})"), WORD),
    }
}

/// 値 `node` の整数の式 (`[0, 2^32)`) とその範囲。値の名前は `prefix` + 番号、値ごとの範囲は `ranges`。
///
/// # 契約
/// - 前: `ranges` はブロックの `node` より前の値の範囲 @caller
/// - 拒む: 線形でない値なら `None` (変数どうしの積・上位の積、ビットごとの演算、ずらす量が定数でないシフト、除数が定数でない割り算、読み出しの値)
/// - 後: 値 `node` を `[0, 2^32)` の整数とした式 (Bin::apply・Wide::apply と同じ値) と、値の範囲 @test(constant_divisions_become_multiplications)
///
/// 篩型で絞らない: 範囲の並びはどの長さでも (届かない値は線形でないものとして拒む)
#[flux_rs::spec(fn(char, &Block, &[Range], Node) -> Option<(String, Range)>)]
fn expr(prefix: char, block: &Block, ranges: &[Range], node: Node) -> Option<(String, Range)> {
    let name = |value: Value| alloc::format!("{prefix}{}", value.0);
    let range = |value: Value| ranges.get(value.index()).copied().unwrap_or(WORD);
    let constant = |value: Value| match block.node(value)? {
        Node::Const(k) => Some(k),
        Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => None,
    };
    let signed = |x: &str| alloc::format!("(ite (>= {x} 2147483648) (- {x} {MODULUS}) {x})");
    let half = 1i128 << 31;
    Some(match node {
        Node::Const(k) => (alloc::format!("{k}"), (i128::from(k), i128::from(k))),
        Node::Input(input) => (String::from(input_name(input)), WORD),
        Node::Load(_) | Node::Un(..) => return None,
        Node::Select(c, a, b) => (alloc::format!("(ite (distinct {} 0) {} {})", name(c), name(a), name(b)), (range(a).0.min(range(b).0), range(a).1.max(range(b).1))),
        Node::Bin(op, a, b) => {
            let (ra, rb) = (range(a), range(b));
            // 掛ける・ずらす相手の定数 (可換な積は左の定数も)。
            let (x, rx, k) = match (constant(b), op.commutes()) {
                (None, true) => (name(b), rb, constant(a)),
                (k, _) => (name(a), ra, k),
            };
            match op {
                Bin::Add => wrap(&alloc::format!("(+ {} {})", name(a), name(b)), (ra.0.saturating_add(rb.0), ra.1.saturating_add(rb.1))),
                Bin::Sub => wrap(&alloc::format!("(- {} {})", name(a), name(b)), (ra.0.saturating_sub(rb.1), ra.1.saturating_sub(rb.0))),
                Bin::Eq => (alloc::format!("(ite (= {} {}) 1 0)", name(a), name(b)), (0, 1)),
                Bin::Ult => (alloc::format!("(ite (< {} {}) 1 0)", name(a), name(b)), (0, 1)),
                Bin::Slt => (alloc::format!("(ite (< {} {}) 1 0)", signed(&name(a)), signed(&name(b))), (0, 1)),
                Bin::Mul => {
                    let k = i128::from(k?);
                    wrap(&alloc::format!("(* {x} {k})"), (rx.0.saturating_mul(k), rx.1.saturating_mul(k)))
                }
                Bin::MulHighU => {
                    let k = i128::from(k?);
                    (alloc::format!("(div (* {x} {k}) {MODULUS})"), (rx.0.saturating_mul(k) >> 32, rx.1.saturating_mul(k) >> 32))
                }
                Bin::MulHigh => wrap(&alloc::format!("(div (* {} {}) {MODULUS})", signed(&x), k?.cast_signed()), (half.saturating_neg(), half.saturating_sub(1))),
                Bin::Shl => {
                    let shift = k? % 32;
                    wrap(&alloc::format!("(* {x} {})", 1u64 << shift), (rx.0.saturating_mul(1i128 << shift), rx.1.saturating_mul(1i128 << shift)))
                }
                Bin::Shr => {
                    let shift = k? % 32;
                    // 範囲は 32 ビットの中なので、符号なしの値を下へ丸めて割る。
                    (alloc::format!("(div {x} {})", 1u64 << shift), (rx.0 >> shift, rx.1 >> shift))
                }
                // 算術シフトは符号つきの値を下へ丸めて割る。
                Bin::Sar => wrap(&alloc::format!("(div {} {})", signed(&x), 1u64 << (k? % 32)), (half.saturating_neg(), half.saturating_sub(1))),
                Bin::And | Bin::Or | Bin::Xor => return None,
            }
        }
        Node::Wide(op, hi, lo, divisor) => {
            // 上位が 0 か下位の符号の続きなら、被除数は下位の値 (符号なしか符号つき) そのもの。
            let extends = matches!(block.node(hi), Some(Node::Bin(Bin::Sar, x, k)) if x == lo && constant(k).is_some_and(|k| k % 32 == 31));
            let n = match (constant(hi), extends) {
                (Some(0), _) => name(lo),
                (_, true) => signed(&name(lo)),
                (Some(_) | None, false) => {
                    let high = if matches!(op, Wide::DivS | Wide::RemS | Wide::OverS) { signed(&name(hi)) } else { name(hi) };
                    alloc::format!("(+ (* {high} {MODULUS}) {})", name(lo))
                }
            };
            (wide(op, &n, constant(divisor)?), WORD)
        }
    })
}

/// 被除数 `n` (64 ビットの整数の式) を定数 `d` で割る演算 `op` の整数の式 (Wide::apply と同じ: #DE になる入力の商と余りは
/// 0、溢れは 1)。
///
/// # 契約
/// - 前: `n` は `op` の符号の 64 ビットの被除数の式 @caller
/// - 後: `op` の `[0, 2^32)` の整数の式。符号つきは 0 の方向へ丸める商と、被除数と同じ符号の余り
///
/// 篩型で絞らない: 除数はどの値でも (0 なら Wide::apply と同じく商と余りは 0 の式)
#[flux_rs::spec(fn(Wide, &str, u32) -> String)]
fn wide(op: Wide, n: &str, d: u32) -> String {
    let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
    if d == 0 {
        return String::from("0");
    }
    let (q, low, high, divisor) = if signed {
        let divisor = d.cast_signed();
        let ad = divisor.unsigned_abs();
        // 0 の方向へ丸める: |n| / |d| を下へ丸め、符号を付け直す。
        let magnitude = alloc::format!("(div (ite (>= {n} 0) {n} (- {n})) {ad})");
        let q = if divisor < 0 { alloc::format!("(ite (>= {n} 0) (- {magnitude}) {magnitude})") } else { alloc::format!("(ite (>= {n} 0) {magnitude} (- {magnitude}))") };
        (q, "-2147483648", "2147483648", alloc::format!("{divisor}"))
    } else {
        (alloc::format!("(div {n} {d})"), "0", MODULUS, alloc::format!("{d}"))
    };
    let over = alloc::format!("(or (< {q} {low}) (>= {q} {high}))");
    match op {
        // 収まる商は [-2^31, 2^32) の中、余りの絶対値は除数より小さいので、どちらも一度だけ回り込む。
        Wide::DivU | Wide::DivS => alloc::format!("(ite {over} 0 {})", wrap(&q, (-0x8000_0000i128, 0xFFFF_FFFFi128)).0),
        Wide::RemU | Wide::RemS => alloc::format!("(ite {over} 0 {})", wrap(&alloc::format!("(- {n} (* {q} {divisor}))"), (-0xFFFF_FFFFi128, 0xFFFF_FFFFi128)).0),
        Wide::OverU | Wide::OverS => alloc::format!("(ite {over} 1 0)"),
    }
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
/// - 後: 入口の状態を `[0, 2^32)` の整数とし、どこかの statepoint の値が違う場合があるかの QF_LIA の問い。ソルバが unsat と答えれば同値 @test(constant_divisions_become_multiplications)
pub fn linear_equivalence(a: &Block, b: &Block) -> Result<String, Linear> {
    comparable(a, b).map_err(Linear::Shape)?;
    if !a.effects.is_empty() || !b.effects.is_empty() {
        return Err(Linear::Effects);
    }
    let mut out = String::from("(set-logic QF_LIA)\n");
    for input in Reg::ALL.map(Input::Reg).into_iter().chain([Input::Flags, Input::FsBase, Input::GsBase]) {
        let name = input_name(input);
        out.push_str(&alloc::format!("(declare-const {name} Int)\n(assert (and (<= 0 {name}) (< {name} {MODULUS})))\n"));
    }
    for (prefix, block) in [('a', a), ('b', b)] {
        let mut ranges = alloc::vec::Vec::with_capacity(block.nodes.len());
        for (at, node) in (0u32..).zip(&block.nodes) {
            let (value, range) = expr(prefix, block, &ranges, *node).ok_or(Linear::NonLinear(Value(at)))?;
            ranges.push(range);
            out.push_str(&alloc::format!("(define-fun {prefix}{at} () Int {value})\n"));
        }
    }
    out.push_str("(assert (or false");
    for (x, y) in a.steps.iter().zip(&b.steps) {
        for (xv, yv) in x.after.values().zip(y.after.values()) {
            out.push_str(&alloc::format!("\n  (distinct a{} b{})", xv.0, yv.0));
        }
    }
    out.push_str("))\n");
    out.push_str(CHECK);
    Ok(out)
}
