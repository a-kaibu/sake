//! 最適化の段の SSE の浮動小数点の番人: 計算が MXCSR の例外のフラグを変えうるなら命令の前の状態で参照実行器へ
//! 抜ける条件。スカラー ([`super::float`]) は一つの値を i32 の真偽で、パック ([`super::packed`]) は欄ごとの v128 の
//! マスクで比べ、全ての欄で成り立つかを `all_true` で確かめる。条件の組み立ては同じ (入力が非正規化数でも NaN でも
//! なく、結果が正規化数か正確な 0)。

use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::Predicate;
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
    gt: Instruction<'static>,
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
            gt: Instruction::F32Gt,
            eq: Instruction::F32Eq,
            min_normal: Instruction::F32Const(f32::MIN_POSITIVE.into()),
            infinity: Instruction::F32Const(f32::INFINITY.into()),
            zero: Instruction::F32Const(0.0f32.into()),
        },
        Shape::Scalar(Size::Double) => Compare {
            abs: Instruction::F64Abs,
            ge: Instruction::F64Ge,
            lt: Instruction::F64Lt,
            gt: Instruction::F64Gt,
            eq: Instruction::F64Eq,
            min_normal: Instruction::F64Const(f64::MIN_POSITIVE.into()),
            infinity: Instruction::F64Const(f64::INFINITY.into()),
            zero: Instruction::F64Const(0.0f64.into()),
        },
        Shape::Packed(Size::Single) => Compare {
            abs: Instruction::F32x4Abs,
            ge: Instruction::F32x4Ge,
            lt: Instruction::F32x4Lt,
            gt: Instruction::F32x4Gt,
            eq: Instruction::F32x4Eq,
            min_normal: Instruction::V128Const(splat32(f32::MIN_POSITIVE.to_bits())),
            infinity: Instruction::V128Const(splat32(f32::INFINITY.to_bits())),
            zero: Instruction::V128Const(0),
        },
        Shape::Packed(Size::Double) => Compare {
            abs: Instruction::F64x2Abs,
            ge: Instruction::F64x2Ge,
            lt: Instruction::F64x2Lt,
            gt: Instruction::F64x2Gt,
            eq: Instruction::F64x2Eq,
            min_normal: Instruction::V128Const(splat64(f64::MIN_POSITIVE.to_bits())),
            infinity: Instruction::V128Const(splat64(f64::INFINITY.to_bits())),
            zero: Instruction::V128Const(0),
        },
    }
}

/// 番人を通った (NaN でない) 二つの値の間の述語の形。
pub(super) enum Relation {
    /// 値に依らず決まる (UNORD は偽、ORD は真)。
    Always(bool),
    /// 比べる命令 (一つ目、二つ目の順に積む)。
    Test(Instruction<'static>),
}

/// 述語 `predicate` の、NaN でない二つの値の間の形。
///
/// # 契約
/// - 後: 形 `shape` の比べる命令 (NaN が無いので、NLT は「以上」、NLE は「より大きい」)、UNORD は偽、ORD は真
pub(super) const fn relation(predicate: Predicate, shape: Shape) -> Relation {
    let [eq, ne, lt, le, gt, ge] = match shape {
        Shape::Scalar(Size::Single) => [Instruction::F32Eq, Instruction::F32Ne, Instruction::F32Lt, Instruction::F32Le, Instruction::F32Gt, Instruction::F32Ge],
        Shape::Scalar(Size::Double) => [Instruction::F64Eq, Instruction::F64Ne, Instruction::F64Lt, Instruction::F64Le, Instruction::F64Gt, Instruction::F64Ge],
        Shape::Packed(Size::Single) => [Instruction::F32x4Eq, Instruction::F32x4Ne, Instruction::F32x4Lt, Instruction::F32x4Le, Instruction::F32x4Gt, Instruction::F32x4Ge],
        Shape::Packed(Size::Double) => [Instruction::F64x2Eq, Instruction::F64x2Ne, Instruction::F64x2Lt, Instruction::F64x2Le, Instruction::F64x2Gt, Instruction::F64x2Ge],
    };
    match predicate {
        Predicate::Equal => Relation::Test(eq),
        Predicate::NotEqual => Relation::Test(ne),
        Predicate::Less => Relation::Test(lt),
        Predicate::LessEqual => Relation::Test(le),
        Predicate::NotLessEqual => Relation::Test(gt),
        Predicate::NotLess => Relation::Test(ge),
        Predicate::Unordered => Relation::Always(false),
        Predicate::Ordered => Relation::Always(true),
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

    /// 局所変数 `local` が、下に溢れずに丸めた正規化数か (NaN は偽) を積む。最小の正規化数ちょうどは、それより小さい値を
    /// 切り上げたもの (指数の範囲を限らずに丸めれば小さすぎるので UE) かもしれないので偽にする。
    ///
    /// # 契約
    /// - 後: |x| が最小の正規化数より大きく無限大より小さければ真を、スカラーは i32 の真偽、パックは欄ごとのマスクで積む命令を足す @test(a_result_rounded_up_to_the_smallest_normal_raises_underflow)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shape, u32) -> ())]
    fn shape_normal(&mut self, shape: Shape, local: u32) {
        let smallest = compare(shape).min_normal;
        self.shape_between(shape, local, smallest);
    }

    /// 局所変数 `local` の絶対値が定数 `above` より大きく無限大より小さいか (NaN は偽) を積む。
    ///
    /// # 契約
    /// - 前: `above` は形 `shape` の定数の命令 @caller
    /// - 後: above < |x| < 無限大 なら真を、スカラーは i32 の真偽、パックは欄ごとのマスクで積む命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shape, u32, Instruction) -> ())]
    fn shape_between(&mut self, shape: Shape, local: u32, above: Instruction<'static>) {
        let c = compare(shape);
        self.op(Instruction::LocalGet(local));
        self.op(c.abs.clone());
        self.op(above);
        self.op(c.gt);
        self.op(Instruction::LocalGet(local));
        self.op(c.abs);
        self.op(c.infinity);
        self.op(c.lt);
        self.shape_join(shape, true);
    }

    /// スタックの上の条件が (パックは全ての欄で) 成り立たなければ、命令の前の状態 `before` で参照実行器へ抜ける。
    ///
    /// # 契約
    /// - 前: スタックの上に形 `shape` の条件が一つある @caller
    /// - 後: 条件が偽なら `before` で Interpret で抜ける命令を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shape, Option<Step>, u32) -> ())]
    fn require_all(&mut self, shape: Shape, before: Option<Step>, step: u32) {
        match shape {
            Shape::Scalar(_) => {}
            Shape::Packed(Size::Single) => self.op(Instruction::I32x4AllTrue),
            Shape::Packed(Size::Double) => self.op(Instruction::I64x2AllTrue),
        }
        self.op(Instruction::I32Eqz);
        self.exit_if(before, step, Code::Interpret);
    }

    /// CVTSS2SD・CVTSD2SS の番人: 大きさ `from` の値 `b` をもう一方の大きさにした値が `r`。
    ///
    /// # 契約
    /// - 前: 局所変数 `b`・`r` は計算してある @caller
    /// - 後: 広げる変換は `b` が非正規化数か NaN なら、狭める変換は `r` が下に溢れていない正規化数でも 0 からの 0 でもなければ `before` で Interpret で抜ける命令を足す @test(conversions_run_the_same_as_the_reference_on_special_values)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32, u32, Option<Step>, u32) -> ())]
    pub(super) fn resized_low_guard(&mut self, from: Size, b: u32, r: u32, before: Option<Step>, step: u32) {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32, u32, Option<Step>, u32) -> ())]
    pub(super) fn resized_guard(&mut self, from: Size, b: u32, r: u32, before: Option<Step>, step: u32) {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Size, u32, Option<Step>, u32) -> ())]
    pub(super) fn int_range_guard(&mut self, size: Size, r: u32, before: Option<Step>, step: u32) {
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
    /// なく、結果 (MIN・MAX は入力の一つ、比較はマスクなので除く) が正規化数か正確な 0 でなければ、命令の前の状態 `before` で
    /// 参照実行器へ抜ける。パックは全ての欄で成り立つときだけ抜けない。
    ///
    /// # 契約
    /// - 前: 局所変数 `operands` の a・b (結果の条件がある演算では r も) は計算してある @caller
    /// - 後: 確かめる条件があれば、成り立たないときに `before` で Interpret で抜ける命令を足す。無ければ何も足さない @test(sse_blocks_run_the_same_as_the_reference_in_the_optimizing_tier) @test(packed_sse_runs_the_same_as_the_reference_in_the_optimizing_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数はどの値でも (命令を書くだけ)
    #[flux_rs::spec(fn(&mut Self, Shape, Arith, Operands, Option<Step>, u32) -> ())]
    pub(super) fn guard(&mut self, shape: Shape, op: Arith, operands: Operands, before: Option<Step>, step: u32) {
        let Operands { a, b, r, a_known, b_known, same } = operands;
        let checks: [(bool, u32); 2] = match op {
            Arith::Sqrt => [(!b_known, b), (false, a)],
            Arith::Add | Arith::Sub | Arith::Mul | Arith::Div | Arith::Min | Arith::Max | Arith::Compare(_) => [(!a_known, a), (!b_known && !same, b)],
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
            Arith::Min | Arith::Max | Arith::Compare(_) => None,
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
        self.require_all(shape, before, step);
    }
}
