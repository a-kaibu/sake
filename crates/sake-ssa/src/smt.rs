//! 翻訳の検証の問い: 二つのブロックが、同じ入口の状態と同じメモリの内容から、同じ作用 (番地と
//! 書く値) と同じ statepoint を持つことを、SMT-LIB2 (QF_BV) の充足可能性の問いにする。
//!
//! 二つのブロックの作用は一つずつ対応し (数・種類・幅が同じ)、k 番目の読み出しは同じ変数 `lk` を
//! 読む。どこかの番地・書く値・statepoint の値が違う場合があるかを問い、ソルバが unsat と答えれば
//! 同値である。k 番目より前の作用の番地と値が全て等しい限りメモリの内容も等しいので、読み出しの
//! 値を共有してよい (違う番地を読んだなら、その違いがまず問いに引っかかる)。

use alloc::string::String;
use core::fmt::Write;

use crate::ir::{Bin, Block, EffectId, Kind, Lanes, Node, Un, Value, Wide, position};
use crate::isa::{Action, Entry, Isa, Seen, Statepoint, Word};

mod float;
mod integer;
mod outcome;
pub(crate) mod vector;

/// 問いの終わり。問いは量化子も配列も無いビット列だけなので、z3 のビット列用の手順 (qfbv: 簡約・等式の
/// 消去・ビットへの展開・SAT) で解かせる。汎用の手順 (then simplify solve-eqs smt) は、フラグの合成が
/// 長く続くブロック (smt の試験の種 95) で 37 秒かかった (qfbv は 0.1 秒)。
const CHECK: &str = "(check-sat-using qfbv)\n";

pub use self::float::interpreted;
pub use self::integer::{Linear, linear_equivalence};
pub use self::outcome::outcome;
pub(crate) use self::outcome::float_code;

/// 問いにできない (形の違う) 二つのブロック。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 最初のアドレスか終わった理由が違う。
    Entry,
    /// 命令の数か、命令の作用の範囲か、命令の不可分さ (LOCK) が違う。
    Steps,
    /// 作用の種類か幅が違う。
    Effects,
    /// 約束 ([`Block::well_formed`]) が成り立たない。
    Malformed,
}

/// 種類 `kind` の値のビットの数。
///
/// # 契約
/// - 後: 一語なら一語のビットの数、128 ビットの値なら 128
///
/// 篩型で絞らない: 一語のビットの数は CPU の種類ごとの定数
#[flux_rs::spec(fn(Kind) -> u32)]
const fn bits<W: Word>(kind: Kind) -> u32 {
    match kind {
        Kind::Word => W::BITS,
        Kind::Vector => u128::BITS,
    }
}

/// 定数 `k` の式 (一語のビットの数の 16 進)。
///
/// # 契約
/// - 後: `k` の SMT-LIB2 の一語の定数 @test(smt_operations_mean_what_eval_computes)
fn constant<W: Word>(k: W) -> String {
    let digits = position(W::BITS >> 2);
    alloc::format!("#x{k:0digits$x}")
}

/// # 契約
/// - 後: 演算 `op` の SMT-LIB2 の関数の名前
const fn bin_name(op: Bin) -> &'static str {
    match op {
        Bin::Add => "bvadd",
        Bin::Sub => "bvsub",
        Bin::And => "bvand",
        Bin::Or => "bvor",
        Bin::Xor => "bvxor",
        Bin::Shl => "bvshl",
        Bin::Shr => "bvlshr",
        Bin::Sar => "bvashr",
        Bin::Eq => "=",
        Bin::Ult => "bvult",
        Bin::Slt => "bvslt",
        Bin::Mul | Bin::MulHigh | Bin::MulHighU => "bvmul",
    }
}

/// 単項演算 `op` を `a` に施した一語の式: 0 のビットの数は、下 (上) から見て最初に 1 のビットの
/// 位置を、一語のビットの数から 0 まで入れ子の ite で選ぶ (0 なら一語のビットの数)。
///
/// # 契約
/// - 後: `op a` の SMT-LIB2 の一語の式 (Un::apply と同じ値) @test(smt_operations_mean_what_eval_computes)
fn un_expr<W: Word>(op: Un, a: &str) -> String {
    let mut out = constant(W::from(W::BITS));
    for k in (0..W::BITS).rev() {
        let bit = match op {
            Un::Ctz => k,
            Un::Clz => W::BITS.wrapping_sub(1).wrapping_sub(k),
        };
        out = alloc::format!("(ite (= ((_ extract {bit} {bit}) {a}) #b1) {} {out})", constant(W::from(k)));
    }
    out
}

/// 値 `node` の式。値の名前は `prefix` + 番号、読み出しの値は `load` の式。
///
/// # 契約
/// - 後: 値 `node` の一語の式 (値の名前は `prefix` + 番号、読み出しの値は `load` の式。シフトの量は一語のビットの数で割った余り、比較は 0 か 1、上位の積は二語へ広げた積の上位) @test(smt_operations_mean_what_eval_computes)
fn expr<W: Word, I: Entry, V: Lanes, L: Fn(EffectId) -> String>(prefix: char, node: Node<W, I, V>, load: L) -> String {
    let (zero, one) = (constant(W::from(0)), constant(W::from(1)));
    let high = |extend: &str, a: Value, b: Value| {
        let bits = W::BITS;
        alloc::format!("((_ extract {} {bits}) (bvmul ((_ {extend} {bits}) {prefix}{}) ((_ {extend} {bits}) {prefix}{})))", bits.saturating_mul(2).saturating_sub(1), a.0, b.0)
    };
    match node {
        Node::Const(k) => constant(k),
        Node::Input(input) => input.name(),
        Node::Load(k) => load(k),
        Node::Bin(op, a, b) => match op {
            // 参照実行器と同じく、シフトの量は一語のビットの数で割った余りだけを使う。
            Bin::Shl | Bin::Shr | Bin::Sar => alloc::format!("({} {prefix}{} (bvand {prefix}{} {}))", bin_name(op), a.0, b.0, constant(W::from(W::BITS.wrapping_sub(1)))),
            Bin::Eq | Bin::Ult | Bin::Slt => alloc::format!("(ite ({} {prefix}{} {prefix}{}) {one} {zero})", bin_name(op), a.0, b.0),
            Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Mul => alloc::format!("({} {prefix}{} {prefix}{})", bin_name(op), a.0, b.0),
            Bin::MulHigh => high("sign_extend", a, b),
            Bin::MulHighU => high("zero_extend", a, b),
        },
        Node::Un(op, a) => un_expr::<W>(op, &alloc::format!("{prefix}{}", a.0)),
        Node::Select(c, a, b) => alloc::format!("(ite (distinct {prefix}{} {zero}) {prefix}{} {prefix}{})", c.0, a.0, b.0),
        Node::Packed(op) => op.formula(|value| alloc::format!("{prefix}{}", value.0)),
        Node::Wide(op, hi, lo, divisor) => wide_expr::<W>(op, &alloc::format!("{prefix}{}", hi.0), &alloc::format!("{prefix}{}", lo.0), &alloc::format!("{prefix}{}", divisor.0)),
    }
}

/// 二語を一語で割る演算 `op` の一語の式。被除数は `hi:lo`、除数は二語へ広げる (符号なしは 0、
/// 符号つきは符号で)。0 で割るか商が一語に収まらなければ商と余りは 0、収まらないかは 1。
///
/// # 契約
/// - 後: `op` の SMT-LIB2 の一語の式 (Wide::apply と同じ値) @test(smt_operations_mean_what_eval_computes)
fn wide_expr<W: Word>(op: Wide, hi: &str, lo: &str, divisor: &str) -> String {
    let (bits, zero, one) = (W::BITS, constant(W::from(0)), constant(W::from(1)));
    let top = bits.wrapping_sub(1);
    let n = alloc::format!("(concat {hi} {lo})");
    let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
    let (extend, quotient, remainder) = if signed { ("sign_extend", "bvsdiv", "bvsrem") } else { ("zero_extend", "bvudiv", "bvurem") };
    let widened = |word: &str| alloc::format!("((_ {extend} {bits}) {word})");
    let d = widened(divisor);
    let q = alloc::format!("({quotient} {n} {d})");
    // 商が一語の (符号つきなら符号を広げた) 値と等しければ収まる。
    let low = alloc::format!("((_ extract {top} 0) {q})");
    let back = widened(&low);
    let by_zero = alloc::format!("(= {divisor} {zero})");
    let over = alloc::format!("(and (not {by_zero}) (distinct {q} {back}))");
    let fault = alloc::format!("(or {by_zero} {over})");
    match op {
        Wide::DivU | Wide::DivS => alloc::format!("(ite {fault} {zero} {low})"),
        Wide::RemU | Wide::RemS => alloc::format!("(ite {fault} {zero} ((_ extract {top} 0) ({remainder} {n} {d})))"),
        Wide::OverU | Wide::OverS => alloc::format!("(ite {over} {one} {zero})"),
    }
}

/// ブロック `block` の `k` 番目の読み込みの値を、一語に広げた式。
///
/// # 契約
/// - 後: ブロック `block` の `k` 番目の作用の読み出しの値 `lk` を一語に 0 で広げた式 (作用が無ければ一語として)
fn load_name<M: Isa>(block: &Block<M>, effect: EffectId) -> String {
    let k = effect.0;
    let bits = block.effects.get(effect.index()).map_or(M::Word::BITS, |effect| effect.loaded_bits());
    match M::Word::BITS.checked_sub(bits) {
        Some(rest) if rest > 0 => alloc::format!("((_ zero_extend {rest}) l{k})"),
        Some(_) | None => alloc::format!("l{k}"),
    }
}

/// ブロック `block` の値を、名前 `prefix` + 番号の定義として書く。
///
/// # 契約
/// - 拒む: `out` へ書けなければ `Err` (String への書き込みは失敗しない)
/// - 後: ブロック `block` の各値を、名前 `prefix` + 番号の定義として `out` の末尾へ書く
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで書いた問い。equivalence と outcome は失敗のとき問いを捨てる
fn define<M: Isa>(out: &mut String, prefix: char, block: &Block<M>) -> core::fmt::Result {
    for (at, (node, kind)) in block.nodes.iter().zip(block.kinds()).enumerate() {
        writeln!(out, "(define-fun {prefix}{at} () (_ BitVec {}) {})", bits::<M::Word>(kind), expr(prefix, *node, |k| load_name(block, k)))?;
    }
    Ok(())
}

/// 二つのブロックを比べられるか: どちらも値の番号の約束を守り、同じ入口・止まる所と同じ数の命令。
///
/// # 契約
/// - 拒む: どちらかの約束が成り立たなければ `Malformed`、入口か止まる理由が違えば `Entry`、命令の数が違えば `Steps`
/// - 後: 二つのブロックを問いにできる
fn comparable<M: Isa>(a: &Block<M>, b: &Block<M>) -> Result<(), Shape> {
    if !a.well_formed() || !b.well_formed() {
        return Err(Shape::Malformed);
    }
    if a.start != b.start || a.stop != b.stop {
        return Err(Shape::Entry);
    }
    if a.steps.len() != b.steps.len() {
        return Err(Shape::Steps);
    }
    Ok(())
}

/// 二つのブロックが違う場合があるかの問い。ソルバが `unsat` と答えれば同値。
///
/// # Errors
///
/// 形が違えば [`Shape`]。
///
/// # 契約
/// - 拒む: 形が違えば `Shape` (comparable の誤りに加え、命令の作用の範囲か不可分さが違えば `Steps`、作用の種類か幅が違えば `Effects`)
/// - 後: 同じ入口の状態と同じ読み出しの値から、どこかの作用の番地・書く値・statepoint の値が違う場合があるかの問い。ソルバが unsat と答えれば同値 @test(smt_finds_a_wrong_transformation) @test(simplify_is_equivalent_on_random_blocks)
/// - 失敗: 何も変えない @test(smt_finds_a_wrong_transformation)
pub fn equivalence<M: Isa>(a: &Block<M>, b: &Block<M>) -> Result<String, Shape> {
    comparable(a, b)?;
    if a.steps.iter().zip(&b.steps).any(|(x, y)| (x.first, x.end, x.atomicity) != (y.first, y.end, y.atomicity)) {
        return Err(Shape::Steps);
    }
    if a.effects.len() != b.effects.len() || !a.effects.iter().zip(&b.effects).all(|(x, y)| x.same_kind(y)) {
        return Err(Shape::Effects);
    }
    let mut out = String::new();
    query(&mut out, a, b).map_err(|_| Shape::Malformed)?;
    Ok(float::asked(&out, CHECK))
}

/// # 契約
/// - 前: `a` と `b` は comparable で、作用の種類と幅が一つずつ同じ @caller
/// - 拒む: `out` へ書けなければ `Err` (String への書き込みは失敗しない)
/// - 後: 変数の宣言、二つのブロックの値の定義、違う場合の主張を `out` の末尾へ書く
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで書いた問い。equivalence は失敗のとき問いを捨てる
fn query<M: Isa>(out: &mut String, a: &Block<M>, b: &Block<M>) -> core::fmt::Result {
    for input in M::Input::all() {
        writeln!(out, "(declare-const {} (_ BitVec {}))", input.name(), bits::<M::Word>(input.kind()))?;
    }
    for (k, effect) in a.effects.iter().enumerate() {
        if effect.yields() {
            writeln!(out, "(declare-const l{k} (_ BitVec {}))", effect.loaded_bits())?;
        }
    }
    define(out, 'a', a)?;
    define(out, 'b', b)?;
    out.push_str("(assert (or false");
    let zero = constant(M::Word::from(0));
    let differ = |out: &mut String, x: Value, y: Value, seen: Seen| match seen {
        Seen::NonZero => write!(out, "\n  (distinct (= a{} {zero}) (= b{} {zero}))", x.0, y.0),
        Seen::Low(bits) => {
            let top = bits.saturating_sub(1);
            write!(out, "\n  (distinct ((_ extract {top} 0) a{}) ((_ extract {top} 0) b{}))", x.0, y.0)
        }
    };
    // 種類が同じ作用は、使う値の数と並びも同じ。
    for (x, y) in a.effects.iter().zip(&b.effects) {
        for (at, (xv, yv)) in x.operands().zip(y.operands()).enumerate() {
            differ(out, xv, yv, x.seen(at))?;
        }
    }
    for (x, y) in a.steps.iter().zip(&b.steps) {
        for (at, (xv, yv)) in x.after.values().zip(y.after.values()).enumerate() {
            differ(out, xv, yv, Seen::Low(bits::<M::Word>(M::State::operand(at))))?;
        }
    }
    out.push_str("))\n");
    Ok(())
}
