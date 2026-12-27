//! 高品質の補間 (`InterpolationModeHighQualityBilinear`・`HighQualityBicubic`) で絵を伸び縮みさせる時の混ぜ方
//! (guest/gdiphq.c)。
//!
//! 元の画素 i の重みは、描く先の画素の位置の周りで核を画素の幅だけ積分したもの (縮める時は核を縮む比で広げる)。
//! 核は双一次なら三角、双三次なら a=-1 の三次曲線。横に混ぜた行を、次に縦に混ぜる。位置は 16.16 の固定小数点。

mod table;
#[cfg(test)]
mod tests;

use sake_geom::Size;
use sake_vector::real::Real;

use crate::paint::sample::Boxed;

/// 固定小数点 16.16 の 1。
const ONE: i64 = 0x1_0000;

/// 画素の中心と左端の差。
const HALF: i64 = 0x8000;

/// ちょうど 2 分の 1 に縮める双三次の、内側の 8 画素の重み (2 の 14 乗分のいくつ)。
const HALVED: [i32; 8] = [0, -512, 0, 4608, 8192, 4608, 0, -512];

/// 2 分の 1 に縮める専用の重みを使うのに要る、内側の描く先の画素の数。
const HALVED_LEAST: i64 = 16;

/// 混ぜる核。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    /// 高品質の双一次。
    Tent,
    /// 高品質の双三次。
    Cubic,
}

impl Kernel {
    /// 核の半径 (元の画素)。
    #[must_use]
    pub const fn radius(self) -> u32 {
        match self {
            Self::Tent => 1,
            Self::Cubic => 2,
        }
    }
}

/// 一つの向きの伸び縮み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Axis {
    /// 元の画素の数。
    source: i64,
    /// 描く先の一画素の進み (16.16)。
    step: i64,
    /// 重みの届く幅の半分 (16.16)。
    support: i64,
    /// 距離に掛ける値 (16.16)。
    scale: i64,
    /// 核。
    kernel: Kernel,
}

/// 16.16 に丸める。単精度で 65536 倍して半分を足し、切り下げる。
fn fixed(value: Real) -> i64 {
    i64::from((value * Real::from_int(0x1_0000) + Real::HALF).floored())
}

impl Axis {
    /// 元の `source` 画素を、描く先の `dest` 画素に置く向き。大きさが無ければ `None`。
    fn new(size: Size<i32>, kernel: Kernel) -> Option<Axis> {
        let Size { width: source, height: dest } = size;
        if source <= 0 || dest <= 0 {
            return None;
        }
        let reach = match kernel {
            Kernel::Tent => 1,
            Kernel::Cubic => 2,
        };
        let (from, to) = (Real::from_int(source), Real::from_int(dest));
        let support = fixed(Real::from_int(source.checked_mul(reach)?) / to).abs().max(i64::from(reach).checked_mul(ONE)?);
        let scale = fixed(Real::from_int(0x1_0000) / Real::from_int(i32::try_from(support).ok()?));
        Some(Axis { source: i64::from(source), step: fixed(from / to), support, scale, kernel })
    }

    /// 描く先の `at` 番目の画素の位置から半画素を引いたもの (16.16)。
    const fn center(&self, at: i64) -> i64 {
        at.saturating_mul(self.step).saturating_sub(HALF)
    }

    /// 位置 `center` の画素に重みを持つ、元の画素の始めと終わり (両端を含む)。
    const fn reach(&self, center: i64) -> (i64, i64) {
        let up = ONE - 1;
        (center.saturating_sub(self.support).saturating_add(up).div_euclid(ONE), center.saturating_add(self.support).saturating_add(up).div_euclid(ONE))
    }

    /// 描く先の `at` 番目の画素に混ぜる元の画素と重み。`drop` は、積分の表を捨てる下の桁の数。
    fn taps(&self, at: i64, drop: u32) -> Vec<Tap> {
        let center = self.center(at);
        let (first, last) = self.reach(center);
        let mut before = 0;
        (first..=last)
            .map(|pixel| {
                let distance = pixel.saturating_mul(ONE).saturating_sub(center).saturating_mul(self.scale).div_euclid(ONE);
                let area = table::area(self.kernel, distance) >> drop;
                let weight = area.saturating_sub(before);
                before = area;
                Tap { at: pixel, weight }
            })
            .collect()
    }

    /// 重みの届く所が全て元の絵の中にある描く先の画素の範囲 (始めを含み、終わりを含まない)。
    ///
    /// GDI+ は次の画素も中にある画素だけを内側にする。
    fn inner(&self, count: i64) -> (i64, i64) {
        let edge = self.source.saturating_sub(1).saturating_mul(ONE);
        let low = self.support.saturating_add(HALF);
        let high = edge.saturating_sub(self.support).saturating_add(HALF);
        if self.step <= 0 || high < 0 {
            return (0, 0);
        }
        let (Some(start), Some(end)) = (low.saturating_add(self.step).saturating_sub(1).checked_div(self.step), high.checked_div(self.step)) else { return (0, 0) };
        (start.min(count), end.min(count).max(start.min(count)))
    }
}

/// 元の一画素と、その重み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tap {
    /// 元の画素の番号。
    pub at: i64,
    /// 重み。
    pub weight: i32,
}

/// 描く先の一列に、横に混ぜる元の画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// 元の画素と重み。
    taps: Vec<Tap>,
    /// 重みの 1 の桁の数。
    bits: u32,
}

/// 成分ごとの和を 2 の `bits` 乗で丸めて割り、色を不透明度以下に収めた色。
fn packed(sums: [i32; 4], bits: u32) -> u32 {
    let [blue, green, red, alpha] = sums.map(|sum| {
        let [low, ..] = (sum >> bits).clamp(0, 255).to_le_bytes();
        low
    });
    u32::from_le_bytes([blue.min(alpha), green.min(alpha), red.min(alpha), alpha])
}

/// 色 `pixel` を重み `weight` で足し込む。
fn add(sums: &mut [i32; 4], pixel: u32, weight: i32) {
    for (sum, byte) in sums.iter_mut().zip(pixel.to_le_bytes()) {
        *sum = sum.saturating_add(i32::from(byte).saturating_mul(weight));
    }
}

/// 重みの 1 が 2 の `bits` 乗の時の、丸めのために先に足す値。
const fn halfway(bits: u32) -> [i32; 4] {
    [1_i32.wrapping_shl(bits.wrapping_sub(1)); 4]
}

impl Column {
    /// 不透明度を掛けた元の画素の色を `color` に聞いて、横に混ぜた色。
    ///
    /// # 契約
    /// - 拒む: `color` の失敗
    /// - 後: 重みを掛けた色の和を丸めた色 @proptest(sake_gdiplus_rules::paint::stretch::tests::one_color_stays_the_same)
    pub fn mix<E>(&self, mut color: impl FnMut(i64) -> Result<u32, E>) -> Result<u32, E> {
        let mut sums = halfway(self.bits);
        for tap in &self.taps {
            add(&mut sums, color(tap.at)?, tap.weight);
        }
        Ok(packed(sums, self.bits))
    }
}

/// 整数で指定した描く先に、高品質の補間で置く絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    /// 描く先 (装置の画素)。
    pub dest: Boxed,
    /// 元の絵の大きさ。
    pub source: Size<u32>,
    /// 核。
    pub kernel: Kernel,
    /// 元の絵の外を折り返しで拾うか (拾わなければ外は透明)。
    pub folded: bool,
    /// 元の範囲が絵の一部か。一部なら列は全て内側の扱いで、行の取捨は [`crate::paint::part::Part::row`] がする。
    pub framed: bool,
}

impl Stretch {
    /// 横と縦の向き。
    fn axes(&self) -> Option<(Axis, Axis)> {
        let (wide, high) = (i32::try_from(self.source.width).ok()?, i32::try_from(self.source.height).ok()?);
        Some((Axis::new(Size { width: wide, height: self.dest.width }, self.kernel)?, Axis::new(Size { width: high, height: self.dest.height }, self.kernel)?))
    }

    /// 測った規則で描けない伸び縮みなら真。
    ///
    /// GDI+ はほぼ 2 分の 1 に縮める双三次を別の手順で描くことがあり、ちょうど 2 分の 1 でない場合は測っていない。
    ///
    /// # 契約
    /// - 後: ちょうど 2 分の 1 と、縮めない大きさは偽 @proptest(sake_gdiplus_rules::paint::stretch::tests::halving_and_growing_are_drawn)
    #[must_use]
    pub fn unmeasured(&self) -> bool {
        let Some((across, _)) = self.axes() else { return true };
        if self.framed && self.kernel == Kernel::Cubic && across.step == 2 * ONE {
            return true;
        }
        let (start, end) = across.inner(i64::from(self.dest.width));
        let inner = end.saturating_sub(start);
        if self.kernel != Kernel::Cubic || inner < HALVED_LEAST || across.step == 2 * ONE {
            return false;
        }
        let (first, _) = across.reach(across.center(start));
        let far = across.center(start).saturating_add(inner.saturating_sub(1).saturating_mul(across.step)).saturating_add(across.support).div_euclid(ONE);
        let short = inner.saturating_mul(2).saturating_add(5).saturating_add(first);
        matches!(far.saturating_sub(short), 0 | 1)
    }

    /// 装置の列 `x` の、横の混ぜ方。描く先の外の列は `None`。
    ///
    /// 双三次の内側の列は、重みを 14 ビットにして混ぜる。
    ///
    /// # 契約
    /// - 後: 描く先の中の列は `Some` で、重みの和はほぼ 1 @proptest(sake_gdiplus_rules::paint::stretch::tests::the_weights_sum_to_one)
    #[must_use]
    pub fn column(&self, x: u32) -> Option<Column> {
        let (across, _) = self.axes()?;
        let at = i64::from(x).checked_sub(i64::from(self.dest.x))?;
        if at < 0 || at >= i64::from(self.dest.width) {
            return None;
        }
        let (start, end) = if self.framed { (0, i64::from(self.dest.width)) } else { across.inner(i64::from(self.dest.width)) };
        if self.kernel != Kernel::Cubic || at < start || at >= end {
            return Some(Column { taps: across.taps(at, 0), bits: 16 });
        }
        if across.step == 2 * ONE && end.saturating_sub(start) >= HALVED_LEAST {
            let (first, _) = across.reach(across.center(at));
            return Some(Column { taps: HALVED.iter().zip(first..).map(|(weight, pixel)| Tap { at: pixel, weight: *weight }).collect(), bits: 14 });
        }
        Some(Column { taps: across.taps(at, 2), bits: 14 })
    }

    /// 装置の行 `y` に、縦に混ぜる元の行と重み。折り返さないなら元の絵の外の行は除く。描く先の外の行は空。
    ///
    /// # 契約
    /// - 後: 折り返さないなら元の絵の中の行だけ @proptest(sake_gdiplus_rules::paint::stretch::tests::rows_are_inside_the_picture)
    #[must_use]
    pub fn rows(&self, y: u32) -> Vec<Tap> {
        let at = i64::from(y).checked_sub(i64::from(self.dest.y)).filter(|at| (0..i64::from(self.dest.height)).contains(at));
        let (Some((_, down)), Some(at)) = (self.axes(), at) else { return Vec::new() };
        let mut taps = down.taps(at, 0);
        taps.retain(|tap| (self.folded || self.framed || (0..down.source).contains(&tap.at)) && tap.weight >> 2 != 0);
        taps
    }
}

/// 横に混ぜた色と [`Stretch::rows`] の重みを、縦に混ぜた色。重みは 14 ビットに切り下げる。
///
/// # 契約
/// - 後: 重みを掛けた色の和を丸めた色 @proptest(sake_gdiplus_rules::paint::stretch::tests::one_color_stays_the_same)
#[must_use]
pub fn upright(taps: &[(Tap, u32)]) -> u32 {
    let mut sums = halfway(14);
    for (tap, pixel) in taps {
        add(&mut sums, *pixel, tap.weight >> 2);
    }
    packed(sums, 14)
}
