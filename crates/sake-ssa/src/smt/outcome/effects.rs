//! 効果が成り立つ条件と、メモリの読み書きの式。

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use sake_cpu::Width;
use sake_num::{Absent, OrAbsent as _};
use crate::smt::expr;
use crate::ir::{Block, Effect, Node, Value};

/// XMM の配列の添字 (XMM の番号 × 4 + 欄) の 5 ビットの定数。
pub(super) fn xmm_index(xmm: u8, lane: u8) -> String {
    alloc::format!("#b{:05b}", (u32::from(xmm & 7) << 2) | u32::from(lane & 3))
}

/// 作用 `effect` が成功する条件の式 (アクセスは種類と幅の述語 `okr8` から `okw32`、例外は条件が 0)。
pub(super) fn succeeds(p: char, k: usize, effect: Effect) -> String {
    let (kind, addr, bits) = match effect {
        Effect::Load { width, addr } => ('r', addr, width.bits()),
        Effect::Store { width, addr, value: _ } => ('w', addr, width.bits()),
        Effect::LoadWide { addr, span } => ('r', addr, span.bytes().saturating_mul(8)),
        Effect::StoreWide { addr, chunk } => ('w', addr, chunk.span().bytes().saturating_mul(8)),
        Effect::Trap { when, trap: _ } => return alloc::format!("(= {p}{} #x00000000)", when.0),
        Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr => return String::from("true"),
        Effect::Float(_) => return alloc::format!("{p}fok{k}"),
        Effect::X87Wait => return alloc::format!("(xwait {p}f{k})"),
        Effect::X87(step) => {
            return match step.stored_bits() {
                Some(bits) => alloc::format!("(and {p}xok{k} (=> {p}xw{k} (okw{bits} {p}{})))", step.addr.0),
                None => alloc::format!("{p}xok{k}"),
            };
        }
    };
    alloc::format!("(ok{kind}{bits} {p}{})", addr.0)
}

/// 失敗したときに報せる番地の値 (メモリのアクセスの番地。他は無い)。
pub(super) const fn fault_addr(effect: Effect) -> Option<Value> {
    match effect {
        Effect::Load { addr, .. } | Effect::Store { addr, .. } | Effect::LoadWide { addr, .. } | Effect::StoreWide { addr, .. } => Some(addr),
        Effect::X87(step) => match step.stored_bits() {
            Some(_) => Some(step.addr),
            None => None,
        },
        Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait => None,
    }
}

/// `m` の `addr` から幅 `width` を読む式 (0 拡張した 32 ビット)。
pub(super) fn read(m: &str, addr: &str, width: Width) -> String {
    let bytes = width.bytes();
    let mut parts = Vec::new();
    for at in (0..bytes).rev() {
        parts.push(alloc::format!("(select {m} (phys (bvadd {addr} #x{at:08x})))"));
    }
    let joined = if parts.len() == 1 { parts.concat() } else { alloc::format!("(concat {})", parts.join(" ")) };
    match width {
        Width::W32 => joined,
        Width::W8 | Width::W16 => alloc::format!("((_ zero_extend {}) {joined})", 32u32.saturating_sub(width.bits())),
    }
}

/// `m` の `addr` へ値 `value` の下位 `width` を書いた配列の式。
pub(super) fn write(m: &str, addr: &str, value: &str, width: Width) -> String {
    let mut out = String::from(m);
    for at in 0..width.bytes() {
        let low = at.saturating_mul(8);
        out = alloc::format!("(store {out} (phys (bvadd {addr} #x{at:08x})) ((_ extract {} {low}) {value}))", low.saturating_add(7));
    }
    out
}

/// まだ書いていない値の定義: 予定の順 `order` と、各値が使える時刻 `times`。
pub(super) struct Pending<'a> {
    pub(super) p: char,
    pub(super) block: &'a Block,
    pub(super) order: &'a [usize],
    pub(super) times: &'a [u32],
}

impl Pending<'_> {
    /// 時刻 `time` までに使える値の定義を、予定の順に `cursor` から書き、`cursor` を進める。
    #[flux_rs::spec(fn(&Self, &mut String, u32, &mut usize) -> core::fmt::Result)]
    pub(super) fn emit_until(&self, out: &mut String, time: u32, cursor: &mut usize) -> core::fmt::Result {
        let p = self.p;
        for &at in self.order.get(*cursor..).absent(Absent::PastEnd, &[]) {
            if self.times.get(at).is_none_or(|t| *t > time) {
                break;
            }
            let node = self.block.nodes.get(at).copied().absent(Absent::PastEnd, Node::Const(0));
            writeln!(out, "(define-fun {p}{at} () (_ BitVec 32) {})", expr(p, node, |k| alloc::format!("{p}l{}", k.0)))?;
            *cursor = cursor.saturating_add(1);
        }
        Ok(())
    }
}
