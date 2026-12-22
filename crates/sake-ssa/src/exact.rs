//! 例外の印を変えずに済む浮動小数点の計算: 計算そのもの ([`crate::ir::vector::FloatBin`] など) と、そうでない入力や結果のときに命令の前の
//! 状態で抜ける条件。Arm64 と x86-64 の持ち上げが使う ([`Floats`])。
//!
//! 抜けるのは、結果が NaN・無限大・非正規化数のときと、下に溢れて 0 になったとき。最小の正規化数ちょうどの結果も、それより小さい値を
//! 切り上げたもの (下位桁あふれの印を立てうる) かもしれないので抜ける。残るのは不正確の印だけで、それが既に立っていて丸めが既定で
//! あることは、CPU ごとの持ち上げが制御の語を見て確かめる。
//!
//! 条件も 128 ビットの値の演算で書く。同じ値の条件を二度確かめないよう、確かめた値を [`Settled`] に覚える。

use alloc::collections::BTreeMap;

use sake_cpu::ieee::Size;

use crate::ir::vector::{FloatBin, FloatUn, Half, Order, Packed, Sign, VectorBin, VectorUn, lane_of};
use crate::ir::{V128, Value};

pub(crate) mod fused;
pub(crate) mod lossless;

/// 計算する欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Extent {
    /// 最下位の一つ。
    Low,
    /// 全て。
    All,
}

impl Extent {
    /// 計算する欄を 1 にした、欄の最上位のビットの集まり ([`Packed::Mask`]) の覆い。
    ///
    /// # 契約
    /// - 後: 最下位の一つなら 1、全てなら欄の数だけの 1 @flux
    #[flux_rs::spec(fn(Extent, Size) -> u64{v: v == 1 || v == 3 || v == 15})]
    const fn cover(self, size: Size) -> u64 {
        match (self, size) {
            (Extent::Low, _) => 1,
            (Extent::All, Size::Single) => 0xF,
            (Extent::All, Size::Double) => 3,
        }
    }
}

/// 不正確の印について、持ち上げが仮定すること。印は一度立つと、プログラムが消すまで立ったままになる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rounding {
    /// 立っている: 丸めた計算も、印を変えずに済む。
    #[default]
    Rounded,
    /// まだ立っていない: 誤差の無い計算だけが、印を変えずに済む。計算ごとに誤差が無いことを確かめる ([`lossless::Lossless`])。
    Exact,
}

/// ブロックの中で、もう確かめた事。
#[derive(Debug, Default)]
pub(crate) struct Settled {
    /// 不正確の印について仮定すること。
    pub(crate) rounding: Rounding,
    /// 制御の語が、丸めが既定で不正確の印が立っている形である。
    pub(crate) steady: bool,
    /// 制御の語の、印の他の所が既定の形である。
    pub(crate) plain: bool,
    /// 非正規化数でも NaN でもない欄の、大きさと範囲。
    readable: BTreeMap<Value, (Size, Extent)>,
}

impl Settled {
    /// # 契約
    /// - 後: 不正確の印について `rounding` を仮定し、まだ何も確かめていない @test(exact_x64_floats_match_the_reference_at_the_edges)
    pub(crate) fn new(rounding: Rounding) -> Settled {
        Settled { rounding, ..Settled::default() }
    }
}

/// 大きさごとの境の値。
struct Bounds {
    /// 最小の正規化数。
    least: u64,
    /// 無限大。
    infinity: u64,
}

/// # 契約
/// - 後: 大きさ `size` の境の値のビット
const fn bounds(size: Size) -> Bounds {
    match size {
        Size::Single => Bounds { least: 0x0080_0000, infinity: 0x7F80_0000 },
        Size::Double => Bounds { least: 0x0010_0000_0000_0000, infinity: 0x7FF0_0000_0000_0000 },
    }
}

/// 単精度の最小の正規化数の、倍精度のビット。
const LEAST_SINGLE: u64 = 0x3810_0000_0000_0000;

/// 浮動小数点の命令を写す途中の、CPU の種類に依らない部品。
pub(crate) trait Floats {
    /// 非正規化数の入力が例外の印を立てるか (x86 の DE)。立てるなら、非正規化数の入力でも抜ける。
    const DENORMALS_SIGNAL: bool;

    /// 128 ビットの値の演算の値を足す。
    ///
    /// # 契約
    /// - 後: `op` の値の番号
    /// - 変える: self
    fn packed(&mut self, op: Packed) -> Value;

    /// 値 `value` を作った 128 ビットの値の演算。
    ///
    /// # 契約
    /// - 拒む: 他の演算の値なら `None`
    /// - 後: `value` を作った演算
    fn made(&self, value: V128) -> Option<Packed>;

    /// 一語 `mask` の `cover` のビットが全て 1 でなければ、命令を完了させない作用を足す。
    ///
    /// # 契約
    /// - 後: 覆いのビットの一つでも 0 なら命令の前の状態で抜ける作用
    /// - 変える: self
    ///
    /// 篩型で絞らない: 覆いはどの値でも
    #[flux_rs::spec(fn(&mut Self, Value, u64) -> ())]
    fn leave_unless(&mut self, mask: Value, cover: u64);

    /// ブロックの中で確かめた事。
    ///
    /// # 契約
    /// - 後: 覚えている事
    /// - 変える: self
    fn settled(&mut self) -> &mut Settled;

    /// 128 ビットの値を作る演算 `op` の値。
    ///
    /// # 契約
    /// - 前: `op` は 128 ビットの値を作る @caller
    /// - 後: `op` の値の番号
    /// - 変える: self
    fn vector(&mut self, op: Packed) -> V128 {
        V128(self.packed(op))
    }

    /// 半分 (一語)。
    ///
    /// # 契約
    /// - 後: `value` の `half` の 64 ビット
    /// - 変える: self
    fn half(&mut self, value: V128, half: Half) -> Value {
        self.packed(Packed::Half(value, half))
    }

    /// 欄ごとの二項演算。
    ///
    /// # 契約
    /// - 後: `a op b` の値
    /// - 変える: self
    fn float(&mut self, op: FloatBin, size: Size, a: V128, b: V128) -> V128 {
        self.lanewise(VectorBin::Float(op, size), a, b)
    }

    /// 欄ごとかビットごとの二項演算。
    ///
    /// # 契約
    /// - 後: `a op b` の値
    /// - 変える: self
    fn lanewise(&mut self, op: VectorBin, a: V128, b: V128) -> V128 {
        self.vector(Packed::Bin(op, [a, b]))
    }

    /// 全ての欄が `bits` の定数。
    ///
    /// # 契約
    /// - 後: 大きさ `size` の全ての欄が `bits` の値
    /// - 変える: self
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&mut Self, Size, u64) -> V128)]
    fn every(&mut self, size: Size, bits: u64) -> V128 {
        let half = match size {
            Size::Single => bits | bits.wrapping_shl(32),
            Size::Double => bits,
        };
        self.vector(Packed::Const([half; 2]))
    }

    /// 0 の欄の覆い。
    ///
    /// # 契約
    /// - 後: +0 か -0 の欄が全て 1、他は 0 の値
    /// - 変える: self
    fn zeros(&mut self, size: Size, x: V128) -> V128 {
        let zero = self.every(size, 0);
        self.float(FloatBin::Compare(Order::Equal), size, x, zero)
    }

    /// 絶対値が `above` より大きい有限の欄の覆い。
    ///
    /// # 契約
    /// - 後: `above` < |x| < 無限大の欄が全て 1、他 (NaN を含む) は 0 の値
    /// - 変える: self
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&mut Self, Size, V128, u64) -> V128)]
    fn finite_above(&mut self, size: Size, x: V128, above: u64) -> V128 {
        let magnitude = self.vector(Packed::Un(VectorUn::Float(FloatUn::Abs, size), x));
        let (above, infinity) = (self.every(size, above), self.every(size, bounds(size).infinity));
        let large = self.float(FloatBin::Compare(Order::Less), size, above, magnitude);
        let small = self.float(FloatBin::Compare(Order::Less), size, magnitude, infinity);
        self.lanewise(VectorBin::And, large, small)
    }

    /// 絶対値が `least` 以上か 0 の欄の覆い。
    ///
    /// # 契約
    /// - 後: |x| が `least` 以上 (無限大を含む) か 0 の欄が全て 1、他 (NaN を含む) は 0 の値
    /// - 変える: self
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&mut Self, Size, V128, u64) -> V128)]
    fn zero_or_from(&mut self, size: Size, x: V128, least: u64) -> V128 {
        let magnitude = self.vector(Packed::Un(VectorUn::Float(FloatUn::Abs, size), x));
        let least = self.every(size, least);
        let large = self.float(FloatBin::Compare(Order::LessEqual), size, least, magnitude);
        let zero = self.zeros(size, x);
        self.lanewise(VectorBin::Or, large, zero)
    }

    /// 覆い `ok` の、計算する欄が全て成り立たなければ抜ける。
    ///
    /// # 契約
    /// - 後: `extent` の欄の一つでも 0 なら命令の前の状態で抜ける作用
    /// - 変える: self
    fn require(&mut self, size: Size, extent: Extent, ok: V128) {
        let mask = self.packed(Packed::Mask(lane_of(size), ok));
        self.leave_unless(mask, extent.cover(size));
    }

    /// `x` の `extent` の欄が、非正規化数でも NaN でもないと覚える。
    ///
    /// # 契約
    /// - 前: `x` の欄は、この後ろでは必ずそう @caller
    /// - 後: 覚えた後の、`x` そのもの
    /// - 変える: self
    fn readable(&mut self, size: Size, extent: Extent, x: V128) -> V128 {
        self.settled().readable.insert(x.0, (size, extent));
        x
    }

    /// `x` の `extent` の欄が、非正規化数でも NaN でもないと覚えているか。
    ///
    /// # 契約
    /// - 後: 同じ大きさの、`extent` を含む欄について覚えていれば真
    /// - 変える: self
    fn known(&mut self, size: Size, extent: Extent, x: V128) -> bool {
        match self.settled().readable.get(&x.0) {
            Some((of, all)) => *of == size && (*all == Extent::All || extent == Extent::Low),
            None => false,
        }
    }

    /// 入力 `x` が、印を立てずに読める欄の覆い。
    ///
    /// # 契約
    /// - 拒む: 確かめてあるか、確かめなくてよければ `None`
    /// - 後: 非正規化数でも NaN でもない欄が全て 1 の値
    /// - 変える: self
    fn input(&mut self, size: Size, extent: Extent, x: V128) -> Option<V128> {
        if self.known(size, extent, x) { None } else { Some(self.zero_or_from(size, x, bounds(size).least)) }
    }

    /// 二つの入力の両方が、非正規化数でも NaN でもなくなければ抜ける。
    ///
    /// # 契約
    /// - 後: `a` か `b` の `extent` の欄に非正規化数か NaN があれば抜ける作用。どちらもそうでないと覚える
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, Size, Extent, [V128; 2]) -> ())]
    fn require_inputs(&mut self, size: Size, extent: Extent, [a, b]: [V128; 2]) {
        let first = self.input(size, extent, a);
        let second = if a == b { None } else { self.input(size, extent, b) };
        let ok = match (first, second) {
            (Some(a), Some(b)) => self.lanewise(VectorBin::And, a, b),
            (Some(ok), None) | (None, Some(ok)) => ok,
            (None, None) => return,
        };
        self.require(size, extent, ok);
        self.readable(size, extent, a);
        self.readable(size, extent, b);
    }

    /// 計算の結果 `r` が、下に溢れていない有限の値か、正確な 0 (`exact` の欄) でなければ抜ける。
    ///
    /// # 契約
    /// - 後: `r` の `extent` の欄が、最小の正規化数より大きい有限の値でも、`exact` でもなければ抜ける作用。`r` を覚える
    /// - 変える: self
    fn require_result(&mut self, size: Size, extent: Extent, r: V128, exact: V128) -> V128 {
        let normal = self.finite_above(size, r, bounds(size).least);
        let ok = self.lanewise(VectorBin::Or, normal, exact);
        self.require(size, extent, ok);
        self.readable(size, extent, r)
    }

    /// 和・差・積・商。丸めは既定とし、誤差の有無は確かめない ([`lossless::Lossless`])。
    ///
    /// # 契約
    /// - 前: `op` は和・差・積・商のどれか。制御の語は確かめてある @caller
    /// - 後: `extent` の欄が `a op b` の値 (他の欄は意味の無い値)。不正確の他の印を変えうるなら抜ける作用を足す @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値の番号はどれでも
    #[flux_rs::spec(fn(&mut Self, FloatBin, Size, Extent, [V128; 2]) -> V128)]
    fn arithmetic(&mut self, op: FloatBin, size: Size, extent: Extent, [a, b]: [V128; 2]) -> V128 {
        if Self::DENORMALS_SIGNAL {
            self.require_inputs(size, extent, [a, b]);
        }
        let r = self.float(op, size, a, b);
        // 結果の 0 が正確なのは、和と差ならいつも、積はどちらかが 0 のとき、商は割られる数が 0 のとき。
        let exact = match op {
            FloatBin::Mul => {
                let (a, b) = (self.zeros(size, a), self.zeros(size, b));
                let either = self.lanewise(VectorBin::Or, a, b);
                let zero = self.zeros(size, r);
                self.lanewise(VectorBin::And, zero, either)
            }
            FloatBin::Div => {
                let (a, zero) = (self.zeros(size, a), self.zeros(size, r));
                self.lanewise(VectorBin::And, zero, a)
            }
            FloatBin::Add | FloatBin::Sub | FloatBin::Least | FloatBin::Most | FloatBin::Compare(_) => self.zeros(size, r),
        };
        self.require_result(size, extent, r, exact)
    }

    /// 平方根。丸めは既定とし、誤差の有無は確かめない ([`lossless::Lossless`])。
    ///
    /// # 契約
    /// - 前: 制御の語は確かめてある @caller
    /// - 後: `extent` の欄が `a` の平方根の値。不正確の他の印を変えうるなら抜ける作用を足す @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    fn root(&mut self, size: Size, extent: Extent, a: V128) -> V128 {
        if Self::DENORMALS_SIGNAL {
            self.require_inputs(size, extent, [a, a]);
        }
        let r = self.vector(Packed::Un(VectorUn::Float(FloatUn::Sqrt, size), a));
        let exact = self.zeros(size, r);
        self.require_result(size, extent, r, exact)
    }

    /// 単精度の欄 (下の二つ) を倍精度へ広げた値。変換は正確なので、制御の語に依らない。
    ///
    /// # 契約
    /// - 後: `extent` の倍精度の欄が `a` の下の欄の値。非正規化数か NaN なら抜ける作用を足す @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    fn promoted(&mut self, extent: Extent, a: V128) -> V128 {
        let r = self.vector(Packed::Un(VectorUn::Change(crate::ir::vector::Change::Promote), a));
        let ok = self.zero_or_from(Size::Double, r, LEAST_SINGLE);
        self.require(Size::Double, extent, ok);
        self.readable(Size::Double, extent, r)
    }

    /// 倍精度の欄を単精度へ狭めた値 (下の二つの欄。上は 0)。丸めは既定とし、誤差の有無は確かめない ([`lossless::Lossless`])。
    ///
    /// # 契約
    /// - 前: 制御の語は確かめてある @caller
    /// - 後: 下の欄が `a` を丸めた値。`extent` の倍精度の欄のどれかが不正確の他の印を変えうるなら抜ける作用を足す @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    fn demoted(&mut self, extent: Extent, a: V128) -> V128 {
        if Self::DENORMALS_SIGNAL {
            self.require_inputs(Size::Double, extent, [a, a]);
        }
        let r = self.vector(Packed::Un(VectorUn::Change(crate::ir::vector::Change::Demote), a));
        // 単精度の値は倍精度で正確なので、範囲も倍精度の欄で比べられる。
        let wide = self.vector(Packed::Un(VectorUn::Change(crate::ir::vector::Change::Promote), r));
        let normal = self.finite_above(Size::Double, wide, LEAST_SINGLE);
        let zero = self.zeros(Size::Double, a);
        let ok = self.lanewise(VectorBin::Or, normal, zero);
        self.require(Size::Double, extent, ok);
        self.readable(Size::Single, extent, r)
    }

    /// 整数の値 `x` (丸めた後) の `extent` の欄が、2 の `power` 乗までの範囲になければ抜ける。
    ///
    /// # 契約
    /// - 前: `power` は 31 から 64 @caller
    /// - 後: 符号つきなら -2^power 以上、符号なしなら 0 以上で、2^power 未満でない欄 (NaN を含む) があれば抜ける作用 @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 指数はどの値でも (定数を作るだけ)
    #[flux_rs::spec(fn(&mut Self, Size, Extent, V128, Sign, u32) -> ())]
    fn require_range(&mut self, size: Size, extent: Extent, x: V128, signed: Sign, power: u32) {
        let (bias, fraction, sign) = match size {
            Size::Single => (127u64, 23, 1u64 << 31),
            Size::Double => (1023, 52, 1 << 63),
        };
        let top = bias.saturating_add(u64::from(power)).wrapping_shl(fraction);
        let least = match signed {
            Sign::Signed => top | sign,
            Sign::Unsigned => 0,
        };
        let (low, high) = (self.every(size, least), self.every(size, top));
        let above = self.float(FloatBin::Compare(Order::LessEqual), size, low, x);
        let below = self.float(FloatBin::Compare(Order::Less), size, x, high);
        let ok = self.lanewise(VectorBin::And, above, below);
        self.require(size, extent, ok);
    }

    /// 最下位の欄が `x` と同じで、なるべく元の計算に近い値 (最下位の欄だけを入れ替える並べ替えと、他の欄を消す覆いを遡る)。
    ///
    /// # 契約
    /// - 後: 大きさ `size` の最下位の欄が `x` と等しい値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    fn lowest(&self, size: Size, x: V128) -> V128 {
        let bytes: u8 = match size {
            Size::Single => 4,
            Size::Double => 8,
        };
        let cover = match size {
            Size::Single => u64::from(u32::MAX),
            Size::Double => u64::MAX,
        };
        let mut x = x;
        loop {
            x = match self.made(x) {
                Some(Packed::Shuffle([a, b], order)) => {
                    let starts = |from: u8| (0..bytes).zip(order).all(|(at, chosen)| chosen & 31 == at.wrapping_add(from));
                    if starts(0) {
                        a
                    } else if starts(16) {
                        b
                    } else {
                        break;
                    }
                }
                Some(Packed::Bin(VectorBin::And, [a, kept])) if matches!(self.made(kept), Some(Packed::Const([low, _])) if low & cover == cover) => a,
                Some(_) | None => break,
            };
        }
        x
    }
}
