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

use crate::ir::{Bin, Block, Effect, Input, Node, Value};

mod outcome;

/// 問いの終わり。z3 に先に式を簡単にさせ (simplify)、変数を一つの値に決める等式を解いて消させて
/// (solve-eqs) から解かせる。前の 2 つは同値な式への書き換えなので答えは変わらず、メモリの模型つきの
/// 問いでは 前処理の無い解き方の半分ほどの時間で答える。
const CHECK: &str = "(check-sat-using (then simplify solve-eqs smt))\n";

pub use outcome::outcome;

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

fn input_name(input: Input) -> &'static str {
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

fn bin_name(op: Bin) -> &'static str {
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
    }
}

const fn bits(width: Width) -> u32 {
    width.bits()
}

/// 値 `node` の式。値の名前は `prefix` + 番号、読み出しの値は `load` の式。
fn expr(prefix: char, node: Node, load: impl Fn(u32) -> String) -> String {
    match node {
        Node::Const(k) => alloc::format!("#x{k:08x}"),
        Node::Input(input) => String::from(input_name(input)),
        Node::Load(k) => load(k),
        Node::Bin(op, a, b) => match op {
            // 参照実行器と同じく、シフトの量は下位 5 ビットだけを使う。
            Bin::Shl | Bin::Shr | Bin::Sar => alloc::format!("({} {prefix}{} (bvand {prefix}{} #x0000001f))", bin_name(op), a.0, b.0),
            Bin::Eq | Bin::Ult | Bin::Slt => alloc::format!("(ite ({} {prefix}{} {prefix}{}) #x00000001 #x00000000)", bin_name(op), a.0, b.0),
            Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor => alloc::format!("({} {prefix}{} {prefix}{})", bin_name(op), a.0, b.0),
        },
        Node::Select(c, a, b) => alloc::format!("(ite (distinct {prefix}{} #x00000000) {prefix}{} {prefix}{})", c.0, a.0, b.0),
    }
}

/// ブロック `block` の `k` 番目の読み込みの値を、32 ビットに広げた式。
fn load_name(block: &Block, k: u32) -> String {
    let width = block.effects.get(usize::try_from(k).unwrap_or(usize::MAX)).map_or(Width::W32, |effect| effect.width());
    match width {
        Width::W32 => alloc::format!("l{k}"),
        Width::W8 | Width::W16 => alloc::format!("((_ zero_extend {}) l{k})", 32u32.saturating_sub(bits(width))),
    }
}

/// ブロック `block` の値を、名前 `prefix` + 番号の定義として書く。
fn define(out: &mut String, prefix: char, block: &Block) -> core::fmt::Result {
    for (at, node) in block.nodes.iter().enumerate() {
        writeln!(out, "(define-fun {prefix}{at} () (_ BitVec 32) {})", expr(prefix, *node, |k| load_name(block, k)))?;
    }
    Ok(())
}

/// 二つのブロックを比べられるか: どちらも値の番号の約束を守り、同じ入口・止まる所と同じ数の命令。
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
pub fn equivalence(a: &Block, b: &Block) -> Result<String, Shape> {
    comparable(a, b)?;
    if a.steps.iter().zip(&b.steps).any(|(x, y)| (x.first, x.end, x.atomicity) != (y.first, y.end, y.atomicity)) {
        return Err(Shape::Steps);
    }
    let same_kind = |x: &Effect, y: &Effect| {
        x.width() == y.width() && matches!((x, y), (Effect::Load { .. }, Effect::Load { .. }) | (Effect::Store { .. }, Effect::Store { .. }))
    };
    if a.effects.len() != b.effects.len() || !a.effects.iter().zip(&b.effects).all(|(x, y)| same_kind(x, y)) {
        return Err(Shape::Effects);
    }
    let mut out = String::from("(set-logic QF_BV)\n");
    query(&mut out, a, b).map_err(|_| Shape::Malformed)?;
    Ok(out)
}

fn query(out: &mut String, a: &Block, b: &Block) -> core::fmt::Result {
    let inputs = Reg::ALL.map(Input::Reg).into_iter().chain([Input::Flags, Input::FsBase, Input::GsBase]);
    for input in inputs {
        writeln!(out, "(declare-const {} (_ BitVec 32))", input_name(input))?;
    }
    for (k, effect) in a.effects.iter().enumerate() {
        if let Effect::Load { width, addr: _ } = effect {
            writeln!(out, "(declare-const l{k} (_ BitVec {}))", bits(*width))?;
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
            (Effect::Load { addr: xa, width: _ } | Effect::Store { addr: xa, width: _, value: _ }, y) => {
                let ya = match y {
                    Effect::Load { addr, width: _ } | Effect::Store { addr, width: _, value: _ } => addr,
                };
                differ(out, xa, ya, u32::MAX)?;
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
