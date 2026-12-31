//! 遅延した形の再構成: 演算と引数から結果・CF・フラグの値を作る式。使う所で使うビットだけを作る。

use sake_cpu::Flags;

use crate::build::{Breadth, Builder, Shift3};
use crate::ir::{Bin, Lazy, LazyKind, LazyOp, Value};
use crate::isa::Isa;

use super::Carry;

/// 幅に切る (一語の幅ならそのまま)。
pub(crate) fn truncated<M: Isa, B: Breadth>(b: &mut Builder<M>, width: B, x: Value) -> Value {
    if width.fills::<M::Word>() { x } else { b.bin_c(Bin::And, x, width.cover()) }
}

/// 遅延した演算の、幅に切った結果 (論理演算は `a` が結果)。
pub(crate) fn lazy_result<M: Isa, B: Breadth>(b: &mut Builder<M>, lazy: Lazy<LazyOp<B>>) -> Value {
    let width = lazy.op.width;
    match lazy.op.kind {
        LazyKind::Logic => truncated::<M, B>(b, width, lazy.a),
        LazyKind::Add => {
            // 足し算・引き算の下位のビットは、幅を越える上位のビットに寄らない (切ってから演算する必要はない)。
            let sum = b.bin(Bin::Add, lazy.a, lazy.b);
            truncated::<M, B>(b, width, sum)
        }
        LazyKind::Sub => {
            let diff = b.bin(Bin::Sub, lazy.a, lazy.b);
            truncated::<M, B>(b, width, diff)
        }
        LazyKind::Adc => {
            let cin = b.flag(lazy.prior, Flags::CF);
            let sum = b.bin(Bin::Add, lazy.a, lazy.b);
            let sum = b.bin(Bin::Add, sum, cin);
            truncated::<M, B>(b, width, sum)
        }
        LazyKind::Sbb => {
            let cin = b.flag(lazy.prior, Flags::CF);
            let diff = b.bin(Bin::Sub, lazy.a, lazy.b);
            let diff = b.bin(Bin::Sub, diff, cin);
            truncated::<M, B>(b, width, diff)
        }
        // シフトの結果はフラグを読まない (回数は引数)。下位のビットは幅を越える上位に寄らない。
        LazyKind::Shl => {
            let shifted = b.bin(Bin::Shl, lazy.a, lazy.b);
            truncated::<M, B>(b, width, shifted)
        }
        LazyKind::Shr => {
            let shifted = b.bin(Bin::Shr, lazy.a, lazy.b);
            truncated::<M, B>(b, width, shifted)
        }
        LazyKind::Sar => {
            let wide = b.sign_extend(width, lazy.a);
            let shifted = b.bin(Bin::Sar, wide, lazy.b);
            truncated::<M, B>(b, width, shifted)
        }
    }
}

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
                LazyKind::Shl => {
                    // 押し出されたビットは a のビット (幅 - 回数)。回数が幅を超えれば 0。
                    let a = truncated::<M, B>(b, op.op.width, op.a);
                    let bits = b.c(M::Word::from(op.op.width.bits()));
                    let at = b.bin(Bin::Sub, bits, op.b);
                    let out = b.bin(Bin::Shr, a, at);
                    let out = b.bin_n(Bin::And, out, 1);
                    let beyond = b.bin(Bin::Ult, bits, op.b);
                    let zero = b.c(M::Word::from(0));
                    b.select(beyond, zero, out)
                }
                LazyKind::Shr => {
                    // 最後に押し出されたビットは a のビット (回数 - 1)。
                    let a = truncated::<M, B>(b, op.op.width, op.a);
                    let less = b.bin_n(Bin::Sub, op.b, 1);
                    let out = b.bin(Bin::Shr, a, less);
                    b.bin_n(Bin::And, out, 1)
                }
                LazyKind::Sar => {
                    // 符号で広げた値のビット (回数 - 1)。回数が幅を超えれば符号のビット。
                    let wide = b.sign_extend(op.op.width, op.a);
                    let less = b.bin_n(Bin::Sub, op.b, 1);
                    let out = b.bin(Bin::Sar, wide, less);
                    b.bin_n(Bin::And, out, 1)
                }
            }
        }
    }
}

/// 遅延した形のフラグを値にする: 演算の状態フラグの式を作り、決めないビットは前の値から合わせる。
pub(crate) fn materialize_lazy<M: Isa, B: Breadth>(b: &mut Builder<M>, lazy: Lazy<LazyOp<B>>) -> Value {
    let zero = b.c(M::Word::from(0));
    let (_, status) = match lazy.op.kind {
        LazyKind::Add => b.add(lazy.op.width, lazy.a, lazy.b, zero),
        LazyKind::Sub => b.sub(lazy.op.width, lazy.a, lazy.b, zero),
        LazyKind::Logic => b.logic(lazy.op.width, lazy.a),
        LazyKind::Adc => {
            let cin = b.flag(lazy.prior, Flags::CF);
            b.add(lazy.op.width, lazy.a, lazy.b, cin)
        }
        LazyKind::Sbb => {
            let cin = b.flag(lazy.prior, Flags::CF);
            b.sub(lazy.op.width, lazy.a, lazy.b, cin)
        }
        LazyKind::Shl => b.shift(Shift3::Shl, lazy.op.width, lazy.a, lazy.b),
        LazyKind::Shr => b.shift(Shift3::Shr, lazy.op.width, lazy.a, lazy.b),
        LazyKind::Sar => b.shift(Shift3::Sar, lazy.op.width, lazy.a, lazy.b),
    };
    let base = lazy.prior;
    b.with(base, M::Word::from(lazy.op.defines()), status)
}
