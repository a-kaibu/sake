//! 80 ビットの形の x87 が、メモリの 32・64 ビットの浮動小数点数を読んで広げる部品。
//!
//! 正規化数を広げると値は変わらず、例外も起きないので、Wasm の整数の命令で組を作る。0・非正規化数・無限大・NaN は
//! `env.float` に任せる (例外と NaN の扱いは参照実行器の関数が決める)。64 ビットの精度のプログラム (Linux の既定) は
//! 読むたびにここを通る。

use sake_ssa::ir::{Step, Value};
use wasm_encoder::{BlockType, Instruction};

use super::extended::Argument;
use crate::float::Op;
use crate::tier::Tier;

/// 読む浮動小数点数の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Narrow {
    Single,
    Double,
}

/// [`Narrow`] の欄の位置。
struct Fields {
    /// 小数部のビットの数。
    fraction: i64,
    /// 指数の欄の全て 1。
    exponent: u32,
    /// 符号のビットの位置。
    sign: i64,
    /// 80 ビットの値の指数の偏り (16383) との差。
    rebias: u32,
}

impl Narrow {
    const fn fields(self) -> Fields {
        match self {
            Narrow::Single => Fields { fraction: 23, exponent: 0xFF, sign: 31, rebias: 16383 - 127 },
            Narrow::Double => Fields { fraction: 52, exponent: 0x7FF, sign: 63, rebias: 16383 - 1023 },
        }
    }
}

impl Tier<'_> {
    /// メモリから読んだ `from` の形の値 `src` の、新しい値の組。
    ///
    /// # 契約
    /// - 後: 参照実行器の FLD と同じ値の組を置く命令を足す。正規化数でなければ `env.float` を呼び、不正確の他の例外が起きるなら `before` で Interpret で抜ける @test(extended_loads_of_every_class_match_the_reference)
    #[flux_rs::spec(fn(&mut Self, Narrow, [Value; 3], Option<Step>, u32) -> u32)]
    pub(super) fn x87_widened(&mut self, from: Narrow, src: [Value; 3], before: Option<Step>, step: u32) -> u32 {
        let l = self.x87.locals;
        let (bits, exponent) = (l.wide[0], l.tmp[1]);
        let Fields { fraction, exponent: all, sign, rebias } = from.fields();
        let (op, high) = match from {
            Narrow::Single => (Op::FromSingle, None),
            Narrow::Double => (Op::FromDouble, Some(src[1])),
        };
        let value = self.x87_fresh();
        self.x87_lanes(src[0], high);
        self.op(Instruction::LocalTee(bits));
        self.op(Instruction::I64Const(fraction));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I32WrapI64);
        self.konst(all);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalTee(exponent));
        // 指数の欄が 0 でも全て 1 でもない。
        self.konst(1);
        self.op(Instruction::I32Sub);
        self.konst(all.saturating_sub(1));
        self.op(Instruction::I32LtU);
        self.op(Instruction::If(BlockType::Empty));
        // 整数部の 1 を最上位に置き、小数部をその下へ寄せる。
        self.op(Instruction::LocalGet(bits));
        self.op(Instruction::I64Const(63i64.saturating_sub(fraction)));
        self.op(Instruction::I64Shl);
        self.op(Instruction::I64Const(i64::MIN));
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalSet(value));
        self.op(Instruction::LocalGet(bits));
        self.op(Instruction::I64Const(sign));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I32WrapI64);
        self.konst(15);
        self.op(Instruction::I32Shl);
        self.op(Instruction::LocalGet(exponent));
        self.konst(rebias);
        self.op(Instruction::I32Add);
        self.op(Instruction::I32Or);
        self.op(Instruction::LocalSet(l.exponent(value)));
        self.op(Instruction::Else);
        self.x87_float(op, [Argument::Lanes(src), Argument::Zero], value, before, step);
        self.x87_answered_exponent(value);
        self.op(Instruction::End);
        value
    }
}
