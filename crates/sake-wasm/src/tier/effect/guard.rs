//! 最適化の段の SSE の浮動小数点の番人: 計算が MXCSR の例外のフラグを変えうるなら命令の前の状態で参照実行器へ
//! 抜ける条件。スカラー ([`super::float`]) は一つの値を i32 の真偽で、パック ([`super::packed`]) は欄ごとの v128 の
//! マスクで比べ、全ての欄で成り立つかを `all_true` で確かめる。条件の組み立ては同じ (入力が非正規化数でも NaN でも
//! なく、結果が正規化数か正確な 0)。

use sake_cpu::ieee::Size;
use sake_ssa::ir::{Arith, Step};
use wasm_encoder::Instruction;

use super::super::Tier;
use super::packed::{splat32, splat64};
use crate::abi::Code;

/// 番人を比べる形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// スカラーの一つの値 (i32 の真偽)。
    Scalar(Size),
    /// パックの全ての欄 (v128 の欄ごとのマスク)。
    Packed(Size),
}

/// 形ごとの、大きさを比べる命令と定数 (パックは全ての欄に同じ定数)。
struct Compare {
    abs: Instruction<'static>,
    ge: Instruction<'static>,
    lt: Instruction<'static>,
    eq: Instruction<'static>,
    /// 最小の正規化数。
    min_normal: Instruction<'static>,
    /// 無限大。
    infinity: Instruction<'static>,
    /// 0。
    zero: Instruction<'static>,
}

/// 形 `shape` の比べる命令と定数。
///
/// # 契約
/// - 後: スカラーの単精度は f32、倍精度は f64、パックの単精度は f32x4、倍精度は f64x2 の命令と定数
fn compare(shape: Shape) -> Compare {
    match shape {
        Shape::Scalar(Size::Single) => Compare {
            abs: Instruction::F32Abs,
            ge: Instruction::F32Ge,
            lt: Instruction::F32Lt,
            eq: Instruction::F32Eq,
            min_normal: Instruction::F32Const(f32::MIN_POSITIVE.into()),
            infinity: Instruction::F32Const(f32::INFINITY.into()),
            zero: Instruction::F32Const(0.0f32.into()),
        },
        Shape::Scalar(Size::Double) => Compare {
            abs: Instruction::F64Abs,
            ge: Instruction::F64Ge,
            lt: Instruction::F64Lt,
            eq: Instruction::F64Eq,
            min_normal: Instruction::F64Const(f64::MIN_POSITIVE.into()),
            infinity: Instruction::F64Const(f64::INFINITY.into()),
            zero: Instruction::F64Const(0.0f64.into()),
        },
        Shape::Packed(Size::Single) => Compare {
            abs: Instruction::F32x4Abs,
            ge: Instruction::F32x4Ge,
            lt: Instruction::F32x4Lt,
            eq: Instruction::F32x4Eq,
            min_normal: Instruction::V128Const(splat32(f32::MIN_POSITIVE.to_bits())),
            infinity: Instruction::V128Const(splat32(f32::INFINITY.to_bits())),
            zero: Instruction::V128Const(0),
        },
        Shape::Packed(Size::Double) => Compare {
            abs: Instruction::F64x2Abs,
            ge: Instruction::F64x2Ge,
            lt: Instruction::F64x2Lt,
            eq: Instruction::F64x2Eq,
            min_normal: Instruction::V128Const(splat64(f64::MIN_POSITIVE.to_bits())),
            infinity: Instruction::V128Const(splat64(f64::INFINITY.to_bits())),
            zero: Instruction::V128Const(0),
        },
    }
}

/// 結果が 0 で正確なのはどの入力が 0 のときか (それ以外の 0 は下に溢れた結果)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZeroFrom {
    /// どの入力からでも正確 (足し算・引き算・平方根)。
    Any,
    /// どちらかの入力が 0 のときだけ (掛け算)。
    Either,
    /// 一つ目 (割られる数) が 0 のときだけ (割り算)。
    First,
}

/// 番人が読む局所変数と、確かめなくてよい入力。
#[derive(Clone, Copy, Debug)]
pub(super) struct Operands {
    /// 一つ目のオペランド。
    pub(super) a: u32,
    /// 二つ目のオペランド。
    pub(super) b: u32,
    /// 結果。
    pub(super) r: u32,
    /// 一つ目がこの周の計算の作った正規化数か 0 (入力の条件を確かめない)。
    pub(super) a_known: bool,
    /// 二つ目がこの周の計算の作った正規化数か 0。
    pub(super) b_known: bool,
    /// 二つ目が一つ目と同じ値 (二つ目の入力の条件を確かめない)。
    pub(super) same: bool,
}

impl Tier<'_> {
    /// 局所変数 `local` が 0 か最小の正規化数以上の大きさか (非正規化数と NaN は偽) を積む。無限大の入力は結果が
    /// 無限大か NaN か 0 になり、0 は 0 の入力 (割られる数) からのときだけ正確なので、結果の条件が見分ける。
    ///
    /// # 契約
    /// - 後: |x| が最小の正規化数以上か x が 0 なら真を、スカラーは i32 の真偽、パックは欄ごとのマスクで積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shape, u32) -> ())]
    fn shape_not_denormal(&mut self, shape: Shape, local: u32) {
        let c = compare(shape);
        self.op(Instruction::LocalGet(local));
        self.op(c.abs);
        self.op(c.min_normal);
        self.op(c.ge);
        self.shape_zero(shape, local);
        self.shape_join(shape, false);
    }

    /// 局所変数 `local` が正規化数か (NaN は偽) を積む。
    ///
    /// # 契約
    /// - 後: |x| が最小の正規化数以上で無限大より小さければ真を、スカラーは i32 の真偽、パックは欄ごとのマスクで積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shape, u32) -> ())]
    fn shape_normal(&mut self, shape: Shape, local: u32) {
        let c = compare(shape);
        self.op(Instruction::LocalGet(local));
        self.op(c.abs.clone());
        self.op(c.min_normal);
        self.op(c.ge);
        self.op(Instruction::LocalGet(local));
        self.op(c.abs);
        self.op(c.infinity);
        self.op(c.lt);
        self.shape_join(shape, true);
    }

    /// 局所変数 `local` が 0 (+0 か -0) かを積む。
    ///
    /// # 契約
    /// - 後: x == 0 なら真を、スカラーは i32 の真偽、パックは欄ごとのマスクで積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shape, u32) -> ())]
    fn shape_zero(&mut self, shape: Shape, local: u32) {
        let c = compare(shape);
        self.op(Instruction::LocalGet(local));
        self.op(c.zero);
        self.op(c.eq);
    }

    /// スタックの上の二つの条件の論理積 (`and`) か論理和を積む。
    ///
    /// # 契約
    /// - 前: スタックの上に形 `shape` の条件が二つある @caller
    /// - 後: スカラーは i32.and・i32.or、パックは v128.and・v128.or の命令を足す
    /// - 変える: self
    fn shape_join(&mut self, shape: Shape, and: bool) {
        self.op(match (shape, and) {
            (Shape::Scalar(_), true) => Instruction::I32And,
            (Shape::Scalar(_), false) => Instruction::I32Or,
            (Shape::Packed(_), true) => Instruction::V128And,
            (Shape::Packed(_), false) => Instruction::V128Or,
        });
    }

    /// 演算 `op` の番人: 入力 (平方根は二つ目だけ。分かっている値と一つ目と同じ二つ目は除く) が非正規化数でも NaN でも
    /// なく、結果 (MIN・MAX は入力の一つなので除く) が正規化数か正確な 0 でなければ、命令の前の状態 `before` で
    /// 参照実行器へ抜ける。パックは全ての欄で成り立つときだけ抜けない。
    ///
    /// # 契約
    /// - 前: 局所変数 `operands` の a・b・r は計算してある @caller
    /// - 後: 確かめる条件があれば、成り立たないときに `before` で Interpret で抜ける命令を足す。無ければ何も足さない @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(packed_sse_runs_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shape, Arith, Operands, Option<Step>, u32) -> ())]
    pub(super) fn guard(&mut self, shape: Shape, op: Arith, operands: Operands, before: Option<Step>, step: u32) {
        let Operands { a, b, r, a_known, b_known, same } = operands;
        let checks: [(bool, u32); 2] = match op {
            Arith::Sqrt => [(!b_known, b), (false, a)],
            Arith::Add | Arith::Sub | Arith::Mul | Arith::Div | Arith::Min | Arith::Max => [(!a_known, a), (!b_known && !same, b)],
        };
        let mut terms = 0u32;
        for (check, local) in checks {
            if check {
                self.shape_not_denormal(shape, local);
                if terms > 0 {
                    self.shape_join(shape, true);
                }
                terms = terms.saturating_add(1);
            }
        }
        // 結果の条件: 正規化数か、正確な 0。0 で割ると結果は無限大か NaN なので、この条件が抜けさせる。
        let zero_from = match op {
            Arith::Add | Arith::Sub | Arith::Sqrt => Some(ZeroFrom::Any),
            Arith::Mul => Some(ZeroFrom::Either),
            Arith::Div => Some(ZeroFrom::First),
            Arith::Min | Arith::Max => None,
        };
        if let Some(zero_from) = zero_from {
            self.shape_normal(shape, r);
            self.shape_zero(shape, r);
            match zero_from {
                ZeroFrom::Any => {}
                // 0 でない入力から 0 になれば下に溢れた (割り算の割る数は 0 でない)。
                ZeroFrom::Either => {
                    self.shape_zero(shape, a);
                    if !same {
                        self.shape_zero(shape, b);
                        self.shape_join(shape, false);
                    }
                    self.shape_join(shape, true);
                }
                ZeroFrom::First => {
                    self.shape_zero(shape, a);
                    self.shape_join(shape, true);
                }
            }
            self.shape_join(shape, false);
            if terms > 0 {
                self.shape_join(shape, true);
            }
            terms = terms.saturating_add(1);
        }
        if terms == 0 {
            return;
        }
        match shape {
            Shape::Scalar(_) => {}
            Shape::Packed(Size::Single) => self.op(Instruction::I32x4AllTrue),
            Shape::Packed(Size::Double) => self.op(Instruction::I64x2AllTrue),
        }
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }
}
