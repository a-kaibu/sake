//! 遅延したフラグを作る式: 状態に置いた演算と引数 ([`LazyOp`]) から EFLAGS を作るブロック。
//!
//! 持ち上げと同じ式 (Builder の add・sub・logic) で作るので、意味は一つしかない。最適化の段は、
//! 遅延したフラグを読む所で使う Wasm の関数をこのブロックから作る (sake-wasm の chain)。式が
//! [`LazyOp::apply`] (参照実行器の alu) と同じ値になることは試験が確かめる。

use alloc::vec::Vec;

use sake_cpu::Reg;
use sake_cpu::inst::Atomicity;

use crate::build::{Breadth, Builder, Shift3};
use crate::isa::Isa;
use crate::ir::{Bin, Block, LazyKind, LazyOp, State, Step, Stop, Value};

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
    let [a, second, ..] = regs;
    let flags = formula(&mut b, op.kind, op.width, op.defines(), a, second, prior);
    let eip = b.c(0);
    let after = State { regs, flags, eip };
    single(b, after)
}

/// `builder` の値を持ち、後の状態が `after` の一つの statepoint だけのブロック (簡約した)。
pub(crate) fn single<M: Isa>(builder: Builder<M>, after: M::State) -> crate::ir::Block<M> {
    let step = Step { first: 0, end: 0, after, atomicity: Atomicity::Plain, lazy: None };
    let block = crate::ir::Block { start: M::Word::from(0), end: M::Word::from(0), nodes: builder.nodes, effects: Vec::new(), steps: alloc::vec![step], stop: Stop::Branch };
    crate::simplify::simplify(&block)
}

/// 遅延した演算 `kind` (幅 `width`、決めるビット `defines`) の後の EFLAGS の値。引数は `a`・`b`、前の EFLAGS は
/// `prior`。CPU の幅によらない (32 ビットの [`materialize`] と 64 ビットの `x64::lazy` が使う)。
pub(crate) fn formula<M: Isa>(builder: &mut Builder<M>, kind: LazyKind, width: impl Breadth, defines: u32, a: Value, b: Value, prior: Value) -> Value {
    let zero = builder.c(M::Word::from(0));
    let (a, b, unshifted) = if matches!(kind, LazyKind::Shl | LazyKind::Shr | LazyKind::Sar) {
        let a = builder.bin_c(Bin::And, a, width.cover());
        let b = builder.bin_n(Bin::And, b, if width.bits() == 64 { 63 } else { 31 });
        let unshifted = builder.bin(Bin::Eq, b, zero);
        (a, b, Some(unshifted))
    } else {
        (a, b, None)
    };
    let (_, status) = match kind {
        LazyKind::Add => builder.add(width, a, b, zero),
        LazyKind::Sub => builder.sub(width, a, b, zero),
        LazyKind::Logic => builder.logic(width, a),
        LazyKind::Adc => {
            let carry = builder.flag(prior, sake_cpu::Flags::CF);
            builder.add(width, a, b, carry)
        }
        LazyKind::Sbb => {
            let carry = builder.flag(prior, sake_cpu::Flags::CF);
            builder.sub(width, a, b, carry)
        }
        LazyKind::Shl => builder.shift(Shift3::Shl, width, a, b),
        LazyKind::Shr => builder.shift(Shift3::Shr, width, a, b),
        LazyKind::Sar => builder.shift(Shift3::Sar, width, a, b),
    };
    let flags = builder.with(prior, M::Word::from(defines), status);
    match unshifted {
        Some(unshifted) => builder.select(unshifted, prior, flags),
        None => flags,
    }
}
