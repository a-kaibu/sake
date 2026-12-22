//! 翻訳の検証の問い: 二つのブロックが、同じ入口の状態と同じメモリの内容から、同じ作用 (番地と
//! 書く値) と同じ statepoint を持つことを、SMT-LIB2 (QF_BV) の充足可能性の問いにする。
//!
//! 二つのブロックの作用は一つずつ対応し (数・種類・幅が同じ)、k 番目の読み出しは同じ変数 `lk` を
//! 読む。どこかの番地・書く値・statepoint の値が違う場合があるかを問い、ソルバが unsat と答えれば
//! 同値である。k 番目より前の作用の番地と値が全て等しい限りメモリの内容も等しいので、読み出しの
//! 値を共有してよい (違う番地を読んだなら、その違いがまず問いに引っかかる)。

use alloc::string::String;
use core::fmt::Write;

use sake_cpu::{Reg, Width};

use crate::ir::{Bin, Block, Effect, EffectId, Input, Node, Un, Value, Wide};

mod integer;
mod outcome;

/// 問いの終わり。問いは量化子も配列も無いビット列だけなので、z3 のビット列用の手順 (qfbv: 簡約・等式の
/// 消去・ビットへの展開・SAT) で解かせる。汎用の手順 (then simplify solve-eqs smt) は、フラグの合成が
/// 長く続くブロック (smt の試験の種 95) で 37 秒かかった (qfbv は 0.1 秒)。
const CHECK: &str = "(check-sat-using qfbv)\n";

pub use self::integer::{Linear, linear_equivalence};
pub use self::outcome::outcome;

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

/// # 契約
/// - 後: 入口の状態 `input` の問いの中の変数の名前 (レジスタの小文字の名前、flags、fs、gs)
const fn input_name(input: Input) -> &'static str {
    match input {
        Input::Reg(reg) => match reg {
            Reg::Eax => "eax",
            Reg::Ecx => "ecx",
            Reg::Edx => "edx",
            Reg::Ebx => "ebx",
            Reg::Esp => "esp",
            Reg::Ebp => "ebp",
            Reg::Esi => "esi",
            Reg::Edi => "edi",
        },
        Input::Flags => "flags",
        Input::FsBase => "fs",
        Input::GsBase => "gs",
    }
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

/// 単項演算 `op` を `a` に施した 32 ビットの式: 0 のビットの数は、下 (上) から見て最初に 1 のビットの
/// 位置を、32 から 0 まで入れ子の ite で選ぶ (0 なら 32)。
///
/// # 契約
/// - 後: `op a` の SMT-LIB2 の 32 ビットの式 (Un::apply と同じ値) @test(smt_operations_mean_what_eval_computes)
fn un_expr(op: Un, a: &str) -> String {
    let mut out = String::from("#x00000020");
    for k in (0..32u32).rev() {
        let (bit, count) = match op {
            Un::Ctz => (k, k),
            Un::Clz => (31u32.saturating_sub(k), k),
        };
        out = alloc::format!("(ite (= ((_ extract {bit} {bit}) {a}) #b1) #x{count:08x} {out})");
    }
    out
}

/// # 契約
/// - 後: 幅 `width` のビット数 @flux
#[flux_rs::spec(fn(Width) -> u32{v: v == 8 || v == 16 || v == 32})]
const fn bits(width: Width) -> u32 {
    width.bits()
}

/// 値 `node` の式。値の名前は `prefix` + 番号、読み出しの値は `load` の式。
///
/// # 契約
/// - 後: 値 `node` の 32 ビットの式 (値の名前は `prefix` + 番号、読み出しの値は `load` の式。シフトの量は下位 5 ビット、比較は 0 か 1、上位の積は符号拡張した 64 ビットの積の上位) @test(smt_operations_mean_what_eval_computes)
///
/// 篩型で絞らない: 読み出しの番号はどの値でも (式の文字列に埋めるだけ)
#[flux_rs::spec(fn<L>(char, Node, L) -> String)]
fn expr<L: Fn(EffectId) -> String>(prefix: char, node: Node, load: L) -> String {
    match node {
        Node::Const(k) => alloc::format!("#x{k:08x}"),
        Node::Input(input) => String::from(input_name(input)),
        Node::Load(k) => load(k),
        Node::Bin(op, a, b) => match op {
            // 参照実行器と同じく、シフトの量は下位 5 ビットだけを使う。
            Bin::Shl | Bin::Shr | Bin::Sar => alloc::format!("({} {prefix}{} (bvand {prefix}{} #x0000001f))", bin_name(op), a.0, b.0),
            Bin::Eq | Bin::Ult | Bin::Slt => alloc::format!("(ite ({} {prefix}{} {prefix}{}) #x00000001 #x00000000)", bin_name(op), a.0, b.0),
            Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor | Bin::Mul => alloc::format!("({} {prefix}{} {prefix}{})", bin_name(op), a.0, b.0),
            // 64 ビットへ符号拡張して掛け、上位の 32 ビットを取る。
            Bin::MulHigh => alloc::format!("((_ extract 63 32) ({} ((_ sign_extend 32) {prefix}{}) ((_ sign_extend 32) {prefix}{})))", bin_name(op), a.0, b.0),
            Bin::MulHighU => alloc::format!("((_ extract 63 32) ({} ((_ zero_extend 32) {prefix}{}) ((_ zero_extend 32) {prefix}{})))", bin_name(op), a.0, b.0),
        },
        Node::Un(op, a) => un_expr(op, &alloc::format!("{prefix}{}", a.0)),
        Node::Select(c, a, b) => alloc::format!("(ite (distinct {prefix}{} #x00000000) {prefix}{} {prefix}{})", c.0, a.0, b.0),
        Node::Wide(op, hi, lo, divisor) => wide_expr(op, &alloc::format!("{prefix}{}", hi.0), &alloc::format!("{prefix}{}", lo.0), &alloc::format!("{prefix}{}", divisor.0)),
    }
}

/// 64 ビットを 32 ビットで割る演算 `op` の 32 ビットの式。被除数は `hi:lo`、除数は 64 ビットへ広げる (符号なしは 0、
/// 符号つきは符号で)。0 で割るか商が 32 ビットに収まらなければ (#DE) 商と余りは 0、収まらないかは 1。
///
/// # 契約
/// - 後: `op` の SMT-LIB2 の 32 ビットの式 (Wide::apply と同じ値) @test(smt_operations_mean_what_eval_computes)
fn wide_expr(op: Wide, hi: &str, lo: &str, divisor: &str) -> String {
    let n = alloc::format!("(concat {hi} {lo})");
    let signed = matches!(op, Wide::DivS | Wide::RemS | Wide::OverS);
    let d = if signed { alloc::format!("((_ sign_extend 32) {divisor})") } else { alloc::format!("((_ zero_extend 32) {divisor})") };
    let (quotient, remainder) = if signed { ("bvsdiv", "bvsrem") } else { ("bvudiv", "bvurem") };
    let q = alloc::format!("({quotient} {n} {d})");
    // 商が 32 ビットの (符号つきなら符号を広げた) 値と等しければ収まる。
    let low = alloc::format!("((_ extract 31 0) {q})");
    let back = if signed { alloc::format!("((_ sign_extend 32) {low})") } else { alloc::format!("((_ zero_extend 32) {low})") };
    let zero = alloc::format!("(= {divisor} #x00000000)");
    let over = alloc::format!("(and (not {zero}) (distinct {q} {back}))");
    let fault = alloc::format!("(or {zero} {over})");
    match op {
        Wide::DivU | Wide::DivS => alloc::format!("(ite {fault} #x00000000 {low})"),
        Wide::RemU | Wide::RemS => alloc::format!("(ite {fault} #x00000000 ((_ extract 31 0) ({remainder} {n} {d})))"),
        Wide::OverU | Wide::OverS => alloc::format!("(ite {over} #x00000001 #x00000000)"),
    }
}

/// ブロック `block` の `k` 番目の読み込みの値を、32 ビットに広げた式。
///
/// # 契約
/// - 後: ブロック `block` の `k` 番目の作用の読み出しの値 `lk` を 32 ビットに 0 で広げた式 (作用が無ければ 32 ビットとして)
///
/// 篩型で絞らない: 読み出しの番号はどの値でも (式の文字列に埋めるだけ)
#[flux_rs::spec(fn(&Block, EffectId) -> String)]
fn load_name(block: &Block, effect: EffectId) -> String {
    let k = effect.0;
    let width = block.effects.get(effect.index()).and_then(|effect| effect.access()).map_or(Width::W32, |(_, width)| width);
    match width {
        Width::W32 => alloc::format!("l{k}"),
        Width::W8 | Width::W16 => alloc::format!("((_ zero_extend {}) l{k})", 32u32.saturating_sub(bits(width))),
    }
}

/// ブロック `block` の値を、名前 `prefix` + 番号の定義として書く。
///
/// # 契約
/// - 拒む: `out` へ書けなければ `Err` (String への書き込みは失敗しない)
/// - 後: ブロック `block` の各値を、名前 `prefix` + 番号の定義として `out` の末尾へ書く
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで書いた問い。equivalence と outcome は失敗のとき問いを捨てる
fn define(out: &mut String, prefix: char, block: &Block) -> core::fmt::Result {
    for (at, node) in block.nodes.iter().enumerate() {
        writeln!(out, "(define-fun {prefix}{at} () (_ BitVec 32) {})", expr(prefix, *node, |k| load_name(block, k)))?;
    }
    Ok(())
}

/// 二つのブロックを比べられるか: どちらも値の番号の約束を守り、同じ入口・止まる所と同じ数の命令。
///
/// # 契約
/// - 拒む: どちらかの約束が成り立たなければ `Malformed`、入口か止まる理由が違えば `Entry`、命令の数が違えば `Steps`
/// - 後: 二つのブロックを問いにできる
fn comparable(a: &Block, b: &Block) -> Result<(), Shape> {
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
pub fn equivalence(a: &Block, b: &Block) -> Result<String, Shape> {
    comparable(a, b)?;
    if a.steps.iter().zip(&b.steps).any(|(x, y)| (x.first, x.end, x.atomicity) != (y.first, y.end, y.atomicity)) {
        return Err(Shape::Steps);
    }
    let same_kind = |x: &Effect, y: &Effect| match (*x, *y) {
        (Effect::Load { width: a, .. }, Effect::Load { width: b, .. }) | (Effect::Store { width: a, .. }, Effect::Store { width: b, .. }) => a == b,
        (Effect::StoreWide { chunk: a, .. }, Effect::StoreWide { chunk: b, .. }) => a.span() == b.span(),
        (Effect::LoadWide { span: a, .. }, Effect::LoadWide { span: b, .. }) => a == b,
        (Effect::LoadLane { of: a, lane: i }, Effect::LoadLane { of: b, lane: j }) => (a, i) == (b, j),
        (Effect::Trap { trap: a, .. }, Effect::Trap { trap: b, .. }) => a == b,
        (Effect::XmmLoad { xmm: a, lane: i }, Effect::XmmLoad { xmm: b, lane: j }) | (Effect::XmmStore { xmm: a, lane: i, .. }, Effect::XmmStore { xmm: b, lane: j, .. }) => (a, i) == (b, j),
        (Effect::Float(a), Effect::Float(b)) => outcome::float_code(a) == outcome::float_code(b),
        (Effect::X87Wait, Effect::X87Wait) => true,
        (Effect::X87(a), Effect::X87(b)) => (a.op, a.at, a.len) == (b.op, b.at, b.len),
        (Effect::Mmx(a), Effect::Mmx(b)) => (a.op, a.at, a.len) == (b.op, b.at, b.len),
        (Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) | Effect::Mmx(_), _) => false,
    };
    if a.effects.len() != b.effects.len() || !a.effects.iter().zip(&b.effects).all(|(x, y)| same_kind(x, y)) {
        return Err(Shape::Effects);
    }
    let mut out = String::from("(set-logic QF_BV)\n");
    query(&mut out, a, b).map_err(|_| Shape::Malformed)?;
    Ok(out)
}

/// # 契約
/// - 前: `a` と `b` は comparable で、作用の種類と幅が一つずつ同じ @caller
/// - 拒む: `out` へ書けなければ `Err` (String への書き込みは失敗しない)
/// - 後: 変数の宣言、二つのブロックの値の定義、違う場合の主張と解く命令を `out` の末尾へ書く
/// - 変える: out
/// - 失敗: 変えうる out — 途中まで書いた問い。equivalence は失敗のとき問いを捨てる
fn query(out: &mut String, a: &Block, b: &Block) -> core::fmt::Result {
    let inputs = Reg::ALL.map(Input::Reg).into_iter().chain([Input::Flags, Input::FsBase, Input::GsBase]);
    for input in inputs {
        writeln!(out, "(declare-const {} (_ BitVec 32))", input_name(input))?;
    }
    for (k, effect) in a.effects.iter().enumerate() {
        if effect.yields() {
            let width = effect.access().map_or(Width::W32, |(_, width)| width);
            writeln!(out, "(declare-const l{k} (_ BitVec {}))", bits(width))?;
        }
    }
    define(out, 'a', a)?;
    define(out, 'b', b)?;
    out.push_str("(assert (or false");
    let differ = |out: &mut String, x: Value, y: Value, mask: u32| {
        write!(out, "\n  (distinct (bvand a{} #x{mask:08x}) (bvand b{} #x{mask:08x}))", x.0, y.0)
    };
    for (x, y) in a.effects.iter().zip(&b.effects) {
        match (*x, *y) {
            (Effect::Store { width, addr: xa, value: xv }, Effect::Store { addr: ya, value: yv, width: _ }) => {
                differ(out, xa, ya, u32::MAX)?;
                differ(out, xv, yv, width.mask())?;
            }
            // 例外は起きるかどうかを比べる。
            (Effect::Trap { when: xw, trap: _ }, Effect::Trap { when: yw, trap: _ }) => {
                write!(out, "\n  (distinct (= a{} #x00000000) (= b{} #x00000000))", xw.0, yw.0)?;
            }
            // 他の作用は使う値 (番地・書く値・オペランド) を全て比べる (種類が同じなので数も同じ)。
            (x, y) => {
                for (xv, yv) in x.operands().zip(y.operands()) {
                    differ(out, xv, yv, u32::MAX)?;
                }
            }
        }
    }
    for (x, y) in a.steps.iter().zip(&b.steps) {
        for (xv, yv) in x.after.values().zip(y.after.values()) {
            differ(out, xv, yv, u32::MAX)?;
        }
    }
    out.push_str("))\n");
    out.push_str(CHECK);
    Ok(())
}
