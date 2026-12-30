//! 遅延した演算の CF (桁上がり・借り) の式。

use sake_cpu::Flags;

use crate::build::{Breadth, Builder};
use crate::ir::{Bin, Lazy, LazyKind, LazyOp, Value};
use crate::isa::{Isa, Word};

use super::{Carry, lazy_result, truncated};

/// 遅延した演算の CF (0 か 1)。`current` は命令の前の遅延した形 (CF を残す演算なら、CF はその `prior` が正しい)。
pub(crate) fn carry_bit<M: Isa, B: Breadth>(b: &mut Builder<M>, carry: Carry<B>, current: Lazy<LazyOp<B>>) -> Value {
    match carry {
        Carry::Value(value) => b.flag(value, Flags::CF),
        Carry::Op(_) if current.op.keeps_carry => b.flag(current.prior, Flags::CF),
        Carry::Op(op) => {
            // 幅に切った引数の対 (Logic と Add は両方は要らないので、要る腕で呼ぶ)。
            let pair = |b: &mut Builder<M>| (truncated::<M, B>(b, op.op.width, op.a), truncated::<M, B>(b, op.op.width, op.b));
            match op.op.kind {
                LazyKind::Logic => b.c(M::Word::from(0)),
                LazyKind::Sub => {
                    let (a, bb) = pair(b);
                    b.bin(Bin::Ult, a, bb)
                }
                LazyKind::Add => {
                    let a = truncated::<M, B>(b, op.op.width, op.a);
                    let r = lazy_result::<M, B>(b, op);
                    b.bin(Bin::Ult, r, a)
                }
                LazyKind::Adc => {
                    // a + b + cin の桁上がり: a + b だけの桁上がりか、和が幅の最大値で cin が 1。
                    let (a, bb) = pair(b);
                    let sum = b.bin(Bin::Add, a, bb);
                    let sum = truncated::<M, B>(b, op.op.width, sum);
                    let overflowed = b.bin(Bin::Ult, sum, a);
                    let cin = b.flag(op.prior, Flags::CF);
                    let top = b.bin_c(Bin::Eq, sum, op.op.width.cover());
                    let crept = b.bin(Bin::And, cin, top);
                    b.bin(Bin::Or, overflowed, crept)
                }
                LazyKind::Sbb => {
                    // a - b - cin の借り: a < b か、a == b で cin が 1。
                    let (a, bb) = pair(b);
                    let borrowed = b.bin(Bin::Ult, a, bb);
                    let cin = b.flag(op.prior, Flags::CF);
                    let even = b.bin(Bin::Eq, a, bb);
                    let crept = b.bin(Bin::And, cin, even);
                    b.bin(Bin::Or, borrowed, crept)
                }
            }
        }
    }
}
