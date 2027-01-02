//! 80 ビットの形の x87 の掛け算 ([`super::inline`])。

use sake_ssa::ir::Step;
use wasm_encoder::{BlockType, Instruction};

use crate::float::Op;
use crate::tier::Tier;

/// 指数の偏りから 1 を引いた数 (積の整数部が 2 ビットのときの指数)。
const PRODUCT_BIAS: u32 = 16382;

impl Tier<'_> {
    /// `a` と `b` の積の新しい値の組。
    ///
    /// # 契約
    /// - 後: 参照実行器の FMUL と同じ値と状態の答えを置く命令を足す。速い経路の条件を外れれば `env.float` を呼ぶ @test(extended_products_match_the_reference)
    #[flux_rs::spec(fn(&mut Self, [u32; 2], Option<Step>, u32) -> u32)]
    pub(super) fn x87_multiplied(&mut self, [a, b]: [u32; 2], before: Option<Step>, step: u32) -> u32 {
        self.x87_inline(Op::Mul, [a, b], before, step, |tier| {
            tier.x87_full_product(a, b);
            tier.x87_normalized_product([a, b]);
        })
    }

    /// 仮数の 128 ビットの積を、上位 `product[0]` と下位 `product[1]` に置く (32 ビットずつ掛けて足す)。
    fn x87_full_product(&mut self, a: u32, b: u32) {
        let [high, low, ll, lh, hl] = self.x87.locals.product;
        for (into, x, x_high, y, y_high) in [(ll, a, false, b, false), (lh, a, false, b, true), (hl, a, true, b, false)] {
            self.x87_half(x, x_high);
            self.x87_half(y, y_high);
            self.op(Instruction::I64Mul);
            self.op(Instruction::LocalSet(into));
        }
        // 中の 32 ビットの和 (low に一度置く)。
        self.x87_half(ll, true);
        self.x87_half(lh, false);
        self.op(Instruction::I64Add);
        self.x87_half(hl, false);
        self.op(Instruction::I64Add);
        self.op(Instruction::LocalSet(low));
        self.x87_half(a, true);
        self.x87_half(b, true);
        self.op(Instruction::I64Mul);
        self.x87_half(lh, true);
        self.op(Instruction::I64Add);
        self.x87_half(hl, true);
        self.op(Instruction::I64Add);
        self.x87_half(low, true);
        self.op(Instruction::I64Add);
        self.op(Instruction::LocalSet(high));
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(32));
        self.op(Instruction::I64Shl);
        self.x87_half(ll, false);
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalSet(low));
    }

    /// i64 の局所変数 `value` の上か下の 32 ビットを積む。
    fn x87_half(&mut self, value: u32, high: bool) {
        self.op(Instruction::LocalGet(value));
        if high {
            self.op(Instruction::I64Const(32));
            self.op(Instruction::I64ShrU);
        } else {
            self.op(Instruction::I64Const(0xFFFF_FFFF));
            self.op(Instruction::I64And);
        }
    }

    /// 128 ビットの積を正規化し、指数と符号を置く。
    fn x87_normalized_product(&mut self, [a, b]: [u32; 2]) {
        let l = self.x87.locals;
        let [high, low, ..] = l.product;
        let exponent = l.tmp[1];
        // 指数: 二つの和から偏りを引き、最上位が 0 なら一つ左へ寄せて 1 減らす。
        for operand in [a, b] {
            self.op(Instruction::LocalGet(l.exponent(operand)));
            self.konst(0x7FFF);
            self.op(Instruction::I32And);
        }
        self.op(Instruction::I32Add);
        self.konst(PRODUCT_BIAS);
        self.op(Instruction::I32Sub);
        self.op(Instruction::LocalSet(exponent));
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::I64Const(0));
        self.op(Instruction::I64GeS);
        self.op(Instruction::If(BlockType::Empty));
        self.op(Instruction::LocalGet(high));
        self.op(Instruction::I64Const(1));
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(63));
        self.op(Instruction::I64ShrU);
        self.op(Instruction::I64Or);
        self.op(Instruction::LocalSet(high));
        self.op(Instruction::LocalGet(low));
        self.op(Instruction::I64Const(1));
        self.op(Instruction::I64Shl);
        self.op(Instruction::LocalSet(low));
        self.op(Instruction::LocalGet(exponent));
        self.konst(1);
        self.op(Instruction::I32Sub);
        self.op(Instruction::LocalSet(exponent));
        self.op(Instruction::End);
        self.op(Instruction::LocalGet(l.exponent(a)));
        self.op(Instruction::LocalGet(l.exponent(b)));
        self.op(Instruction::I32Xor);
        self.konst(0x8000);
        self.op(Instruction::I32And);
        self.op(Instruction::LocalSet(l.sign));
    }
}
