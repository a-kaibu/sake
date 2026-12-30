//! 遅延したフラグを作る式: 状態に置いた演算と引数 ([`LazyOp`]) から EFLAGS を作るブロック。
//!
//! 持ち上げと同じ式 (Builder の add・sub・logic) で作るので、意味は一つしかない。最適化の段は、
//! 遅延したフラグを読む所で使う Wasm の関数をこのブロックから作る (sake-wasm の chain)。式が
//! [`LazyOp::apply`] (参照実行器の alu) と同じ値になることは試験が確かめる。

use alloc::vec::Vec;

use sake_cpu::Reg;
use sake_cpu::inst::Atomicity;

use crate::build::{Builder, Shift3};
use crate::ir::{Bin, Block, LazyKind, LazyOp, State, Step, Stop};

/// 引数 `a` を置くレジスタ。
pub const A: Reg = Reg::Eax;
/// 引数 `b` を置くレジスタ。
pub const B: Reg = Reg::Ecx;

/// 演算 `op` の EFLAGS を作るブロック: 入口の EAX が `a`、ECX が `b`、EFLAGS が前の EFLAGS で、一つの
/// statepoint の EFLAGS が `op.apply(a, b, 前の EFLAGS)`。作用は無く、レジスタは変えない。
///
/// # 契約
/// - 後: 入口の EAX・ECX・EFLAGS を a・b・前の EFLAGS として、一つの statepoint の EFLAGS が op.apply と同じ値になる (簡約した) ブロック @test(lazy_flags_match_the_reference_alu)
#[must_use]
pub fn materialize(op: LazyOp) -> Block {
    let mut b = Builder::default();
    let (regs, prior) = b.entry();
    let (a, bb) = (regs[0], regs[1]);
    let zero = b.c(0);
    let (a, bb, zero_count) = if matches!(op.kind, LazyKind::Shl | LazyKind::Shr | LazyKind::Sar) {
        let a = b.bin_c(Bin::And, a, op.width.mask());
        let bb = b.bin_n(Bin::And, bb, 31);
        let zero_count = b.bin(Bin::Eq, bb, zero);
        (a, bb, Some(zero_count))
    } else {
        (a, bb, None)
    };
    let (_, status) = match op.kind {
        LazyKind::Add => b.add(op.width, a, bb, zero),
        LazyKind::Sub => b.sub(op.width, a, bb, zero),
        LazyKind::Logic => b.logic(op.width, a),
        LazyKind::Adc => {
            let cin = b.flag(prior, sake_cpu::Flags::CF);
            b.add(op.width, a, bb, cin)
        }
        LazyKind::Sbb => {
            let cin = b.flag(prior, sake_cpu::Flags::CF);
            b.sub(op.width, a, bb, cin)
        }
        LazyKind::Shl => b.shift(Shift3::Shl, op.width, a, bb),
        LazyKind::Shr => b.shift(Shift3::Shr, op.width, a, bb),
        LazyKind::Sar => b.shift(Shift3::Sar, op.width, a, bb),
    };
    let flags = b.with(prior, op.defines(), status);
    let flags = match zero_count {
        Some(zero_count) => b.select(zero_count, prior, flags),
        None => flags,
    };
    let eip = b.c(0);
    let after = State { regs, flags, eip };
    let step = Step { first: 0, end: 0, after, atomicity: Atomicity::Plain, lazy: None };
    let block = Block { start: 0, end: 0, nodes: b.nodes, effects: Vec::new(), steps: alloc::vec![step], stop: Stop::Branch };
    crate::simplify::simplify(&block)
}
