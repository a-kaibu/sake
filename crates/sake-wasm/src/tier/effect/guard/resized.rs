//! 幅を変える変換と整数への変換の見張り。

use sake_cpu::ieee::Size;
use sake_ssa::ir::Step;
use wasm_encoder::Instruction;
use crate::tier::Tier;
use crate::tier::effect::packed::{splat32, splat64};
use super::{Shape, compare};

impl Tier<'_> {
    /// CVTSS2SD・CVTSD2SS の番人: 大きさ `from` の値 `b` をもう一方の大きさにした値が `r`。
    ///
    /// # 契約
    /// - 前: 局所変数 `b`・`r` は計算してある @caller
    /// - 後: 広げる変換は `b` が非正規化数か NaN なら、狭める変換は `r` が下に溢れていない正規化数でも 0 からの 0 でもなければ `before` で Interpret で抜ける命令を足す @test(conversions_run_the_same_as_the_reference_on_special_values)
    #[flux_rs::spec(fn(&mut Self, Size, u32, u32, Option<Step>, u32) -> ())]
    pub(in crate::tier::effect) fn resized_low_guard(&mut self, from: Size, b: u32, r: u32, before: Option<Step>, step: u32) {
        let shape = Shape::Scalar(from);
        match from {
            Size::Single => self.shape_not_denormal(shape, b),
            Size::Double => {
                self.shape_normal(Shape::Scalar(Size::Single), r);
                self.shape_zero(shape, b);
                self.shape_join(shape, false);
            }
        }
        self.require_all(shape, before, step);
    }

    /// CVTPS2PD・CVTPD2PS の番人: 大きさ `from` の二つの欄 `b` をもう一方の大きさにした値が `r`。条件はどちらも倍精度の二つの
    /// 欄で比べる (単精度の値は倍精度で正確なので、単精度の範囲をそのまま比べられる)。
    ///
    /// # 契約
    /// - 前: 局所変数 `b`・`r` は計算してある @caller
    /// - 後: 広げる変換はどちらかの欄が非正規化数・無限大・NaN なら、狭める変換はどちらかの欄が下に溢れていない正規化数でも 0 からの 0 でもなければ `before` で Interpret で抜ける命令を足す @test(conversions_run_the_same_as_the_reference_on_special_values)
    #[flux_rs::spec(fn(&mut Self, Size, u32, u32, Option<Step>, u32) -> ())]
    pub(in crate::tier::effect) fn resized_guard(&mut self, from: Size, b: u32, r: u32, before: Option<Step>, step: u32) {
        let shape = Shape::Packed(Size::Double);
        let smallest = f64::from(f32::MIN_POSITIVE).to_bits();
        match from {
            // 広げた値は正確なので、最小の正規化数ちょうどの入力も通す (一つ下の倍精度の値より大きい)。
            Size::Single => {
                self.shape_between(shape, r, Instruction::V128Const(splat64(smallest.wrapping_sub(1))));
                self.shape_zero(shape, r);
            }
            Size::Double => {
                let wide = self.vector_work(0);
                self.shape_zero(shape, b);
                self.op(Instruction::LocalGet(r));
                self.op(Instruction::F64x2PromoteLowF32x4);
                self.op(Instruction::LocalSet(wide));
                self.shape_between(shape, wide, Instruction::V128Const(splat64(smallest)));
            }
        }
        self.shape_join(shape, false);
        self.require_all(shape, before, step);
    }

    /// 符号つきの 32 ビットの整数への変換の番人: 丸めた欄 `r` (大きさ `size` の全ての欄) が範囲の中か。
    ///
    /// # 契約
    /// - 前: 局所変数 `r` は丸めた値 @caller
    /// - 後: どれかの欄が -2^31 以上 2^31 未満でなければ (NaN を含む) `before` で Interpret で抜ける命令を足す @test(conversions_run_the_same_as_the_reference_on_special_values)
    #[flux_rs::spec(fn(&mut Self, Size, u32, Option<Step>, u32) -> ())]
    pub(in crate::tier::effect) fn int_range_guard(&mut self, size: Size, r: u32, before: Option<Step>, step: u32) {
        let shape = Shape::Packed(size);
        let c = compare(shape);
        let bound = |value: f32| Instruction::V128Const(match size {
            Size::Single => splat32(value.to_bits()),
            Size::Double => splat64(f64::from(value).to_bits()),
        });
        self.op(Instruction::LocalGet(r));
        self.op(bound(-2_147_483_648.0));
        self.op(c.ge);
        self.op(Instruction::LocalGet(r));
        self.op(bound(2_147_483_648.0));
        self.op(c.lt);
        self.shape_join(shape, true);
        self.require_all(shape, before, step);
    }
}
