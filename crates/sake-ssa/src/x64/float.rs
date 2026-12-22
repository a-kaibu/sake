//! SSE・SSE2 の浮動小数点の計算・比較・変換の持ち上げ。
//!
//! MXCSR の印を変えない計算だけを、Wasm の SIMD の演算で行う ([`Floats`])。丸めが最も近い値でないか、隠していない例外があるか、不正確の
//! 印 (PE) が立っているという仮定が外れていれば、命令の前で抜ける ([`Exec::steady`])。立っていないという仮定 ([`Rounding::Exact`]) では、
//! 誤差のある計算の前で抜ける ([`Lossless`])。FTZ と DAZ は見なくてよい: 効くのは非正規化数の入力と小さすぎる
//! 結果だけで、どちらも抜ける。比較・最大・最小と正確な変換は、抜けない入力では印も丸めも関わらないので、MXCSR を見ない。
//! 近似の命令 (RCPPS・RSQRTPS など) は持ち上げない。

use sake_cpu::Flags;
use sake_cpu::ieee::Size;
use sake_cpu::inst::sse::{Convert, Float, Lanes, Predicate};
use sake_x64::inst::Place;
use sake_x64::inst::sse::{Lane, Xmm};
use sake_x64::{Reg, Width, XmmReg};

use crate::exact::lossless::Lossless;
use crate::exact::{Extent, Floats, Rounding, Settled};
use crate::ir::vector::{Change, FloatBin, FloatUn, Order, Packed, Sign, Toward, VectorUn};
use crate::ir::{Bin, Node, V128, Value};

use super::Effect;
use super::exec::Exec;

/// MXCSR の、計算の前に確かめるビット: 例外の隠し (7 から 12)、丸めの向き (13・14)、不正確の印 (5)。
const WATCHED: u64 = 0x7FA0;
/// 不正確の印 (PE)。
const INEXACT: u64 = 0x20;
/// 確かめるビットの、そのまま計算してよい値: 全ての例外を隠し、最も近い値へ丸め、不正確の印が立っている。
const STEADY: u64 = 0x1FA0;

impl Floats for Exec<'_> {
    const DENORMALS_SIGNAL: bool = true;

    fn packed(&mut self, op: Packed) -> Value {
        self.b.push(Node::Packed(op))
    }

    fn made(&self, value: V128) -> Option<Packed> {
        self.b.packed(value.0)
    }

    ///
    /// 篩型で絞らない: 覆いはどの値でも
    #[flux_rs::spec(fn(&mut Self, Value, u64) -> ())]
    fn leave_unless(&mut self, mask: Value, cover: u64) {
        self.b.leave_unless(mask, cover, |when| Effect::Leave { when });
    }

    fn settled(&mut self) -> &mut Settled {
        self.settled
    }
}

/// 計算する欄と大きさ。
///
/// # 契約
/// - 後: SS・SD は最下位の一つ、PS・PD は全ての欄
const fn extent(lanes: Lanes) -> Extent {
    match lanes {
        Lanes::Ss | Lanes::Sd => Extent::Low,
        Lanes::Ps | Lanes::Pd => Extent::All,
    }
}

/// 丸めの向き。
///
/// # 契約
/// - 後: 切り捨ての命令なら 0 の方、他は (MXCSR の既定の) 最も近い値
const fn toward(truncate: bool) -> Toward {
    if truncate { Toward::Zero } else { Toward::Nearest }
}

impl Exec<'_> {
    /// MXCSR が、そのまま計算してよい形でなければ抜ける。ブロックの中で一度だけ確かめる (MXCSR はブロックの中で変わらない)。
    ///
    /// # 契約
    /// - 後: まだ確かめていなければ、[`WATCHED`] のビットが [`STEADY`] と違うときに抜ける作用。誤差の無い計算だけを残す持ち上げでは、不正確の印は見ない
    /// - 変える: self.b, self.settled
    fn steady(&mut self) {
        if !self.settled.steady {
            self.settled.steady = true;
            let unseen = match self.settled.rounding {
                Rounding::Rounded => 0,
                Rounding::Exact => INEXACT,
            };
            let watched = self.b.bin_c(Bin::And, self.mxcsr, WATCHED & !unseen);
            let when = self.b.bin_c(Bin::Xor, watched, STEADY & !unseen);
            self.b.effect(Effect::Leave { when });
        }
    }

    /// 最下位の欄だけを使うオペランド (他の欄は意味の無い値)。
    ///
    /// # 契約
    /// - 後: 最下位の欄が、レジスタの最下位の欄か、メモリの 4・8 バイトの値
    /// - 変える: self.b
    fn scalar(&mut self, size: Size, src: Xmm) -> V128 {
        let (width, lane) = match size {
            Size::Single => (Width::W32, Lane::D),
            Size::Double => (Width::W64, Lane::Q),
        };
        match src {
            Xmm::Reg(reg) => self.lowest(size, self.xmm(reg)),
            Xmm::Mem(mem) => {
                let value = self.read(width, Place::Mem(mem));
                self.vector(Packed::Splat(lane, value))
            }
        }
    }

    /// 下の 64 ビットだけを使うオペランド (上は意味の無い値)。
    ///
    /// # 契約
    /// - 後: 下の 64 ビットが、レジスタの下の半分か、メモリの 8 バイトの値
    /// - 変える: self.b
    fn pair(&mut self, src: Xmm) -> V128 {
        self.scalar(Size::Double, src)
    }

    /// 浮動小数点の演算 (ADDPS・MINSD・CMPPD など)。
    ///
    /// # 契約
    /// - 拒む: 近似の演算 (RCP・RSQRT) なら `None`
    /// - 後: 参照実行器の Mxcsr::binary と同じ、`dst` に書く値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn float_op(&mut self, op: Float, lanes: Lanes, dst: XmmReg, src: Xmm) -> Option<V128> {
        let (size, extent) = (lanes.size(), extent(lanes));
        let b = match extent {
            Extent::Low => self.scalar(size, src),
            Extent::All => self.whole(src, true),
        };
        let old = self.xmm(dst);
        let a = match extent {
            Extent::Low => self.lowest(size, old),
            Extent::All => old,
        };
        let value = match op {
            Float::Add => self.computed(FloatBin::Add, size, extent, [a, b]),
            Float::Sub => self.computed(FloatBin::Sub, size, extent, [a, b]),
            Float::Mul => self.computed(FloatBin::Mul, size, extent, [a, b]),
            Float::Div => self.computed(FloatBin::Div, size, extent, [a, b]),
            Float::Sqrt => {
                self.steady();
                let r = self.root(size, extent, b);
                self.kept_root(size, extent, b, r);
                r
            }
            // 小さい (大きい) のが一つ目なら一つ目、他は二つ目。
            Float::Min => self.chosen(FloatBin::Least, size, extent, [b, a]),
            Float::Max => self.chosen(FloatBin::Most, size, extent, [b, a]),
            Float::Compare(predicate) => {
                self.require_inputs(size, extent, [a, b]);
                self.predicate(predicate, size, [a, b])
            }
            Float::Rcp | Float::Rsqrt => return None,
        };
        Some(match extent {
            Extent::Low => self.lowest_from(size, old, value),
            Extent::All => value,
        })
    }

    /// 和・差・積・商。
    ///
    /// # 契約
    /// - 後: MXCSR を確かめてからの [`Floats::arithmetic`] と [`Lossless::kept`]
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, FloatBin, Size, Extent, [V128; 2]) -> V128)]
    fn computed(&mut self, op: FloatBin, size: Size, extent: Extent, values: [V128; 2]) -> V128 {
        self.steady();
        let r = self.arithmetic(op, size, extent, values);
        self.kept(op, size, extent, values, r);
        r
    }

    /// 倍精度の欄を単精度へ狭めた値。
    ///
    /// # 契約
    /// - 後: [`Floats::demoted`] と [`Lossless::kept_narrow`]
    /// - 変える: self
    fn narrowed(&mut self, extent: Extent, b: V128) -> V128 {
        let r = self.demoted(extent, b);
        self.kept_narrow(extent, b, r);
        r
    }

    /// 最大か最小。
    ///
    /// # 契約
    /// - 後: 入力に非正規化数か NaN があれば抜け、他は `op` の値 (入力の一つなので、それも非正規化数でも NaN でもない)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, FloatBin, Size, Extent, [V128; 2]) -> V128)]
    fn chosen(&mut self, op: FloatBin, size: Size, extent: Extent, [a, b]: [V128; 2]) -> V128 {
        self.require_inputs(size, extent, [a, b]);
        let value = self.float(op, size, a, b);
        self.readable(size, extent, value)
    }

    /// NaN でない二つの値の比較の覆い。
    ///
    /// # 契約
    /// - 前: `a` と `b` は NaN でない @caller
    /// - 後: 述語が成り立つ欄が全て 1、他は 0 の値
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Predicate, Size, [V128; 2]) -> V128)]
    fn predicate(&mut self, predicate: Predicate, size: Size, [a, b]: [V128; 2]) -> V128 {
        let (order, [a, b]) = match predicate {
            Predicate::Equal => (Order::Equal, [a, b]),
            Predicate::NotEqual => (Order::NotEqual, [a, b]),
            Predicate::Less => (Order::Less, [a, b]),
            Predicate::LessEqual => (Order::LessEqual, [a, b]),
            Predicate::NotLess => (Order::LessEqual, [b, a]),
            Predicate::NotLessEqual => (Order::Less, [b, a]),
            Predicate::Unordered => return self.every(size, 0),
            Predicate::Ordered => return self.vector(Packed::Const([u64::MAX; 2])),
        };
        self.float(FloatBin::Compare(order), size, a, b)
    }

    /// COMISS・COMISD・UCOMISS・UCOMISD。
    ///
    /// # 契約
    /// - 後: 小さければ CF、等しければ ZF、大きければどれも立てず、OF・SF・AF・PF は 0。非正規化数か NaN なら抜ける @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn compare_flags(&mut self, size: Size, a: XmmReg, b: Xmm) {
        let b = self.scalar(size, b);
        let a = self.lowest(size, self.xmm(a));
        self.require_inputs(size, Extent::Low, [a, b]);
        let less = self.packed(Packed::Test(Order::Less, size, [a, b]));
        let equal = self.packed(Packed::Test(Order::Equal, size, [a, b]));
        let value = self.b.compose(&[(less, Flags::CF), (equal, Flags::ZF)]);
        self.flags.set(self.b, Flags::STATUS, value);
    }

    /// CVTSS2SD・CVTSD2SS。
    ///
    /// # 契約
    /// - 後: 大きさ `from` の最下位の欄をもう一方の大きさにして、`dst` の最下位の欄だけを替えた値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn resize(&mut self, from: Size, dst: XmmReg, src: Xmm) -> V128 {
        let b = self.scalar(from, src);
        let value = match from {
            Size::Single => self.promoted(Extent::Low, b),
            Size::Double => {
                self.steady();
                self.narrowed(Extent::Low, b)
            }
        };
        self.lowest_from(from.other(), self.xmm(dst), value)
    }

    /// 欄の並びの変換 (CVTPS2PD・CVTDQ2PS など)。
    ///
    /// # 契約
    /// - 後: 参照実行器の変換と同じ値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn convert(&mut self, kind: Convert, src: Xmm) -> V128 {
        match kind {
            Convert::Packed(Size::Single) => {
                let b = self.pair(src);
                self.promoted(Extent::All, b)
            }
            Convert::Packed(Size::Double) => {
                let b = self.whole(src, true);
                self.steady();
                self.narrowed(Extent::All, b)
            }
            Convert::IntsToSingles => {
                let b = self.whole(src, true);
                self.steady();
                let value = self.vector(Packed::Un(VectorUn::Change(Change::FromInts(Sign::Signed, Size::Single)), b));
                self.kept_ints(b, value);
                self.readable(Size::Single, Extent::All, value)
            }
            Convert::IntsToDoubles => {
                let b = self.pair(src);
                let value = self.vector(Packed::Un(VectorUn::Change(Change::FromInts(Sign::Signed, Size::Double)), b));
                self.readable(Size::Double, Extent::All, value)
            }
            Convert::SinglesToInts(truncate) => self.integers(Size::Single, truncate, src),
            Convert::DoublesToInts(truncate) => self.integers(Size::Double, truncate, src),
        }
    }

    /// 全ての欄を符号つきの 32 ビットの整数にした値。
    ///
    /// # 契約
    /// - 後: 範囲の外の欄か NaN があれば抜け、他は丸めた整数の欄 (倍精度は下の二つで、上は 0)
    /// - 変える: self
    fn integers(&mut self, size: Size, truncate: bool, src: Xmm) -> V128 {
        let b = self.whole(src, true);
        self.steady();
        let whole = self.vector(Packed::Un(VectorUn::Float(FloatUn::Round(toward(truncate)), size), b));
        self.require_range(size, Extent::All, whole, Sign::Signed, 31);
        self.kept_whole(size, Extent::All, b, whole);
        self.vector(Packed::Un(VectorUn::Change(Change::ToInts(Sign::Signed, size)), whole))
    }

    /// CVTSI2SS・CVTSI2SD。
    ///
    /// # 契約
    /// - 後: 幅 `width` の符号つきの整数を大きさ `size` にして、`dst` の最下位の欄だけを替えた値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn float_from_int(&mut self, size: Size, width: Width, dst: XmmReg, src: Place) -> V128 {
        let value = self.read(width, src);
        let int = self.b.sign_extend(width, value);
        let value = self.vector(Packed::FromWord(Sign::Signed, size, int));
        // 32 ビットの整数は、倍精度でいつも正確。
        if (size, width) != (Size::Double, Width::W32) {
            self.steady();
            if self.unrounded() {
                // 2 の 63 乗へ切り上がった値は、戻すと端へ飽和して元の値に見える。
                self.require_range(size, Extent::Low, value, Sign::Signed, 63);
                let back = self.packed(Packed::ToWord(Sign::Signed, size, value));
                let when = self.b.bin(Bin::Xor, back, int);
                self.b.effect(Effect::Leave { when });
            }
        }
        let value = self.readable(size, Extent::All, value);
        self.lowest_from(size, self.xmm(dst), value)
    }

    /// CVTSS2SI・CVTTSS2SI・CVTSD2SI・CVTTSD2SI。
    ///
    /// # 契約
    /// - 後: `dst` を、丸めた幅 `width` の符号つきの整数 (上は 0) にする。範囲の外か NaN なら抜ける @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    pub(super) fn float_to_int(&mut self, size: Size, truncate: bool, width: Width, dst: Reg, src: Xmm) {
        let b = self.scalar(size, src);
        self.steady();
        let whole = self.vector(Packed::Un(VectorUn::Float(FloatUn::Round(toward(truncate)), size), b));
        self.require_range(size, Extent::Low, whole, Sign::Signed, if width == Width::W64 { 63 } else { 31 });
        self.kept_whole(size, Extent::Low, b, whole);
        let value = self.packed(Packed::ToWord(Sign::Signed, size, whole));
        let value = self.b.bin_c(Bin::And, value, width.mask());
        self.next.set(dst, value);
    }
}
