//! メモリの模型つきの問い: 作用の数や並びの違う二つのブロックが、同じ入口の状態・メモリ・アクセスの
//! 成否から、同じ結果 (どの命令まで完了したか、完了した命令ごとの statepoint とメモリ、失敗した
//! アクセス) になるか。
//!
//! - メモリは番地からバイトへの配列 `mem` で、書き込みは配列を書き換え、読み出しは配列から読む。
//! - アクセスの成否は、種類と幅ごとの番地の述語 (`okr8` から `okw32`) で決まる (同じ番地・幅・種類の
//!   アクセスは同じに成否する。それ以外の約束は置かない)。
//! - 作用は順に行い、失敗した作用で止まる。命令 i は、範囲の作用が全て成功したら完了する。

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use sake_cpu::{Reg, Width};

use super::{Shape, expr, input_name};
use crate::alias::Earlier;
use crate::ir::{Block, Effect, Input, Node};

fn predicate(effect: Effect) -> String {
    let kind = match effect {
        Effect::Load { .. } => 'r',
        Effect::Store { .. } => 'w',
    };
    alloc::format!("ok{kind}{}", effect.width().bits())
}

/// 失敗したアクセスの種類と幅の番号。
fn access_code(effect: Effect) -> u32 {
    let kind = match effect {
        Effect::Load { .. } => 0,
        Effect::Store { .. } => 4,
    };
    let width = match effect.width() {
        Width::W8 => 1,
        Width::W16 => 2,
        Width::W32 => 3,
    };
    kind | width
}

/// `m` の `addr` から幅 `width` を読む式 (0 拡張した 32 ビット)。
fn read(m: &str, addr: &str, width: Width) -> String {
    let bytes = width.bytes();
    let mut parts = Vec::new();
    for at in (0..bytes).rev() {
        parts.push(alloc::format!("(select {m} (bvadd {addr} #x{at:08x}))"));
    }
    let joined = if parts.len() == 1 { parts.concat() } else { alloc::format!("(concat {})", parts.join(" ")) };
    match width {
        Width::W32 => joined,
        Width::W8 | Width::W16 => alloc::format!("((_ zero_extend {}) {joined})", 32u32.saturating_sub(width.bits())),
    }
}

/// `m` の `addr` へ値 `value` の下位 `width` を書いた配列の式。
fn write(m: &str, addr: &str, value: &str, width: Width) -> String {
    let mut out = String::from(m);
    for at in 0..width.bytes() {
        let low = at.saturating_mul(8);
        out = alloc::format!("(store {out} (bvadd {addr} #x{at:08x}) ((_ extract {} {low}) {value}))", low.saturating_add(7));
    }
    out
}

/// ブロック `block` の値・作用・完了・失敗の定義を、名前の頭 `p` で書く。
fn define(out: &mut String, p: char, block: &Block) -> Result<(), Shape> {
    let times = block.times().ok_or(Shape::Malformed)?;
    let mut order: Vec<usize> = (0..block.nodes.len()).collect();
    order.sort_by_key(|at| times.get(*at).copied().unwrap_or(u32::MAX));
    let mut cursor = 0usize;
    let emit_until = |out: &mut String, time: u32, cursor: &mut usize| -> core::fmt::Result {
        while let Some(&at) = order.get(*cursor) {
            if times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            let node = block.nodes.get(at).copied().unwrap_or(Node::Const(0));
            writeln!(out, "(define-fun {p}{at} () (_ BitVec 32) {})", expr(p, node, |k| alloc::format!("{p}l{k}")))?;
            *cursor = cursor.saturating_add(1);
        }
        Ok(())
    };
    let fmt = |_| Shape::Malformed;
    writeln!(out, "(define-fun {p}m0 () (Array (_ BitVec 32) (_ BitVec 8)) mem)").map_err(fmt)?;
    for (k, effect) in block.effects.iter().enumerate() {
        let time = u32::try_from(k).map_err(|_| Shape::Malformed)?;
        emit_until(out, time, &mut cursor).map_err(fmt)?;
        let next = k.saturating_add(1);
        let (addr, width) = match *effect {
            Effect::Load { width, addr } | Effect::Store { width, addr, value: _ } => (alloc::format!("{p}{}", addr.0), width),
        };
        writeln!(out, "(define-fun {p}ok{k} () Bool ({} {addr}))", predicate(*effect)).map_err(fmt)?;
        match *effect {
            Effect::Load { .. } => {
                writeln!(out, "(define-fun {p}l{k} () (_ BitVec 32) {})", read(&alloc::format!("{p}m{k}"), &addr, width)).map_err(fmt)?;
                writeln!(out, "(define-fun {p}m{next} () (Array (_ BitVec 32) (_ BitVec 8)) {p}m{k})").map_err(fmt)?;
            }
            Effect::Store { value, .. } => {
                let stored = write(&alloc::format!("{p}m{k}"), &addr, &alloc::format!("{p}{}", value.0), width);
                writeln!(out, "(define-fun {p}m{next} () (Array (_ BitVec 32) (_ BitVec 8)) {stored})").map_err(fmt)?;
            }
        }
    }
    emit_until(out, u32::MAX, &mut cursor).map_err(fmt)?;
    for (i, step) in block.steps.iter().enumerate() {
        let oks: String = (0..step.end).map(|k| alloc::format!(" {p}ok{k}")).collect();
        writeln!(out, "(define-fun {p}done{i} () Bool (and true{oks}))").map_err(fmt)?;
    }
    // 最初に失敗したアクセス (番地と、種類・幅の番号)。全て成功したら 0。
    let mut addr = String::from("#x00000000");
    let mut code = String::from("#x00000000");
    for (k, effect) in block.effects.iter().enumerate().rev() {
        let at = match *effect {
            Effect::Load { addr, .. } | Effect::Store { addr, .. } => addr,
        };
        addr = alloc::format!("(ite {p}ok{k} {addr} {p}{})", at.0);
        code = alloc::format!("(ite {p}ok{k} {code} #x{:08x})", access_code(*effect));
    }
    writeln!(out, "(define-fun {p}fault () (_ BitVec 32) {addr})\n(define-fun {p}access () (_ BitVec 32) {code})").map_err(fmt)?;
    Ok(())
}

/// 入口の状態・メモリ・アクセスの成否の宣言。
fn header() -> String {
    let mut out = String::from("(set-logic QF_AUFBV)\n");
    let inputs = Reg::ALL.map(Input::Reg).into_iter().chain([Input::Flags, Input::FsBase, Input::GsBase]);
    for input in inputs {
        out.push_str(&alloc::format!("(declare-const {} (_ BitVec 32))\n", input_name(input)));
    }
    out.push_str("(declare-const mem (Array (_ BitVec 32) (_ BitVec 8)))\n");
    // メモリの違いは、違う番地 `probe` があることとして問う (配列どうしの等しさより速い)。
    out.push_str("(declare-const probe (_ BitVec 32))\n");
    for kind in ['r', 'w'] {
        for bits in [8, 16, 32] {
            out.push_str(&alloc::format!("(declare-fun ok{kind}{bits} ((_ BitVec 32)) Bool)\n"));
        }
    }
    out
}

/// ブロック `block` (名前の頭 `p`) の補題: 前の同じ番地・同じ幅の読み出しか書き込みと同じ値を読むと
/// [`crate::alias::earlier`] が見る読み出しの値は、前の読み出しの値か、書いた値の下位の幅に等しい。
/// 式の並び。
fn lemmas(p: char, block: &Block) -> Vec<String> {
    let mut out = Vec::new();
    for (k, effect) in block.effects.iter().enumerate() {
        let same = match crate::alias::earlier(&block.nodes, &block.effects, k) {
            Some(Earlier::Load(j)) => alloc::format!("{p}l{j}"),
            Some(Earlier::Store(value)) => match effect.width() {
                Width::W32 => alloc::format!("{p}{}", value.0),
                Width::W8 | Width::W16 => alloc::format!("(bvand {p}{} #x{:08x})", value.0, effect.width().mask()),
            },
            None => continue,
        };
        out.push(alloc::format!("(= {p}l{k} {same})"));
    }
    out
}

/// 二つのブロックの結果が違う場合があるかの問いの並び。ソルバが全てに `unsat` と答えれば、同じ
/// 結果になる。
///
/// 最後の問いの前の問いは、それぞれのブロックの補題 (書いた値を読む読み出しの値) が常に成り立つ
/// ことを確かめ、最後の問いは補題を仮定して結果の違いを問う (補題はソルバの手間を減らすためで、
/// 補題が成り立つことも問いが確かめるので、答えの正しさは補題の作り方に依らない)。
///
/// # Errors
///
/// 最初のアドレス・終わった理由・命令の数が違うか、約束が成り立たなければ [`Shape`]。
pub fn outcome(a: &Block, b: &Block) -> Result<Vec<String>, Shape> {
    if !a.well_formed() || !b.well_formed() {
        return Err(Shape::Malformed);
    }
    if a.start != b.start || a.stop != b.stop {
        return Err(Shape::Entry);
    }
    if a.steps.len() != b.steps.len() {
        return Err(Shape::Steps);
    }
    let mut queries = Vec::new();
    let mut assumed = String::new();
    for (p, block) in [('a', a), ('b', b)] {
        let lemmas = lemmas(p, block);
        if lemmas.is_empty() {
            continue;
        }
        let mut query = header();
        define(&mut query, p, block)?;
        query.push_str(&alloc::format!("(assert (not (and {})))\n(check-sat)\n", lemmas.join(" ")));
        queries.push(query);
        assumed.push_str(&alloc::format!("(assert (and {}))\n", lemmas.join(" ")));
    }
    let mut out = header();
    define(&mut out, 'a', a)?;
    define(&mut out, 'b', b)?;
    out.push_str(&assumed);
    out.push_str("(assert (or false");
    for (i, (x, y)) in a.steps.iter().zip(&b.steps).enumerate() {
        out.push_str(&alloc::format!("\n  (distinct adone{i} bdone{i})"));
        for (xv, yv) in x.after.values().zip(y.after.values()) {
            out.push_str(&alloc::format!("\n  (and adone{i} (distinct a{} b{}))", xv.0, yv.0));
        }
        out.push_str(&alloc::format!("\n  (and adone{i} (distinct (select am{} probe) (select bm{} probe)))", x.end, y.end));
    }
    out.push_str("\n  (distinct afault bfault)\n  (distinct aaccess baccess)");
    out.push_str("))\n(check-sat)\n");
    queries.push(out);
    Ok(queries)
}
