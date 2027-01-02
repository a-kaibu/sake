//! 64 ビットの遅延したフラグを作る式: 状態に置いた演算と引数から RFLAGS を作るブロック。
//!
//! 持ち上げと同じ式 (Builder の add・sub・logic・shift) で作るので、意味は一つしかない。最適化の段は、遅延した
//! フラグを読む所で使う Wasm の関数をこのブロックから作る (sake-wasm の `wide::flags`)。式が
//! [`LazyOp::apply`](crate::ir::LazyOp::apply) (参照実行器の alu) と同じ値になることは試験が確かめる。

use sake_x64::{Reg, Width};

use crate::build::Builder;
use crate::isa::LazyFlags as _;
use crate::ir::LazyOp;

use super::lift::Entered;
use super::{Block, State, X64};

/// 引数 `a` を置くレジスタ。
pub const A: Reg = Reg::Rax;
/// 引数 `b` を置くレジスタ。
pub const B: Reg = Reg::Rcx;

/// 番号 `code` の遅延した演算の RFLAGS を作るブロック: 入口の RAX が `a`、RCX が `b`、RFLAGS が前の RFLAGS で、一つの
/// statepoint の RFLAGS が `op.apply(a, b, 前の RFLAGS)`。作用は無く、レジスタは変えない。
///
/// # 契約
/// - 拒む: 演算の番号でなければ `None`
/// - 後: 入口の RAX・RCX・RFLAGS を a・b・前の RFLAGS として、一つの statepoint の RFLAGS が op.apply と同じ値になる (簡約した) ブロック @test(the_wide_flags_function_matches_lazy_apply_for_every_op)
#[must_use]
pub fn materialize_code(code: u32) -> Option<Block> {
    LazyOp::<Width>::from_code(code).map(materialize)
}

/// 演算 `op` の式 ([`materialize_code`] の中身)。
fn materialize(op: LazyOp<Width>) -> Block {
    let mut b = Builder::<X64>::default();
    let Entered { regs, flags: prior, fs: _, gs: _, mxcsr: _, xmm } = Entered::push(&mut b);
    // RAX と RCX は Reg::ALL の先頭の二つ ([`A`]・[`B`])。
    let [a, second, ..] = regs;
    let flags = crate::lazy::formula(&mut b, op.kind, op.width, op.defines(), a, second, prior);
    let rip = b.c(0);
    let after = State { regs, flags, rip, xmm };
    crate::lazy::single(b, after)
}
