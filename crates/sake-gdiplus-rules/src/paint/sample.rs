//! 絵を描くときの、描く先の画素と元の画素の対応。

#[cfg(test)]
mod tests;

use sake_vector::real::Real;

use crate::matrix::Matrix;

/// 固定小数点 16.16 の 1。
const ONE: i64 = 0x1_0000;

/// 装置の画素の位置を持つ固定小数点 (32.32) の 1。
const WHOLE: i128 = 0x1_0000_0000;

/// 単精度の数を、下 32 ビットが小数の固定小数点にする。2^24 以上の大きさと、表せないほど細かい数と、数でないものは `None`。
fn fixed(value: Real) -> Option<i128> {
    let bits = value.bits();
    let exponent = bits.wrapping_shr(23) & 0xff;
    let mantissa = i128::from(bits & 0x007f_ffff);
    if bits.wrapping_shl(1) == 0 {
        return Some(0);
    }
    if exponent == 0 || exponent > 150 {
        return None;
    }
    let size = mantissa | 0x0080_0000;
    let size = if let Some(up) = exponent.checked_sub(118) {
        size.checked_shl(up)?
    } else {
        let down = 118_u32.checked_sub(exponent)?;
        let held = size.checked_shr(down)?;
        if held.checked_shl(down)? != size {
            return None;
        }
        held
    };
    if bits & 0x8000_0000 == 0 { Some(size) } else { size.checked_neg() }
}

/// `over / under` (正の `under`) を、半分は大きい方へ丸めた整数。
fn rounded(over: i128, under: i128) -> Option<i64> {
    let twice = over.checked_mul(2)?.checked_add(under)?;
    i64::try_from(twice.checked_div_euclid(under.checked_mul(2)?)?).ok()
}

/// 固定小数点の位置以上の、最小の整数。
fn ceiling(at: i128) -> Option<i64> {
    i64::try_from(at.checked_add(WHOLE.checked_sub(1)?)?.checked_div_euclid(WHOLE)?).ok()
}

/// 整数の位置と大きさの長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Boxed {
    /// 左。
    pub x: i32,
    /// 上。
    pub y: i32,
    /// 幅。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

/// 整数で指定した描く先を、移動と正の拡大だけの変換 `placing` で装置の画素にした横と縦。回転や傾きや反転が
/// あれば `None`。
///
/// 始まりは `x × 横の倍率 + 移動`、長さは `幅 × 横の倍率` を単精度で計算した値で、縦も同じ (guest/gdipxf.golden)。
#[must_use]
pub fn laid(placing: &Matrix, Boxed { x, y, width, height }: Boxed) -> Option<[Laid; 2]> {
    let side = |start: i32, length: i32| Laid { start: Real::from_int(start), length: Real::from_int(length) };
    moved(placing, [side(x, width), side(y, height)])
}

/// 描く先の始まりと長さ `[横, 縦]` に [`laid`] と同じ変換を掛ける。
#[must_use]
pub fn moved(placing: &Matrix, [across, upright]: [Laid; 2]) -> Option<[Laid; 2]> {
    let [m11, m12, m21, m22, dx, dy] = if placing.is_identity() { Matrix::IDENTITY.elements() } else { placing.elements() };
    let straight = m12.is_zero() && m21.is_zero() && Real::ZERO.below(m11) && Real::ZERO.below(m22);
    let side = |Laid { start, length }: Laid, scale: Real, shift: Real| Laid { start: start.times_plus(scale, shift), length: length * scale };
    straight.then(|| [side(across, m11, dx), side(upright, m22, dy)])
}

/// 横と縦の対応が描く画素の長方形 (x, y, 幅, 高さ)。どちらかに描く画素が無ければ幅か高さが 0 以下。32 ビットに入らなければ `None`。
#[must_use]
pub fn covered(across: Span, down: Span) -> Option<Boxed> {
    let ((left, right), (top, bottom)) = (across.pixels(), down.pixels());
    let whole = |value: i64| i32::try_from(value).ok();
    Some(Boxed { x: whole(left)?, y: whole(top)?, width: whole(right.checked_sub(left)?)?, height: whole(bottom.checked_sub(top)?)? })
}

/// 装置の画素で表した、一つの向きの描く先の始まりと長さ。
#[derive(Clone, Copy, Debug)]
pub struct Laid {
    /// 始まり。
    pub start: Real,
    /// 長さ。
    pub length: Real,
}

/// 一つの向きの、元の範囲 (始まりの画素と画素の数)。
#[derive(Clone, Copy, Debug)]
pub struct Taken {
    /// 始まりの画素。
    pub origin: i32,
    /// 画素の数。
    pub length: u32,
}

/// 一つの向きの、描く先と元の範囲の対応。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 描く先の始まり (32.32 の固定小数点)。
    start: i128,
    /// 描く先の長さ (32.32 の固定小数点)。
    length: i128,
    /// 描く画素の始まり。
    first: i64,
    /// 描く画素の次。
    end: i64,
    /// 元の範囲の始まりの画素。
    origin: i32,
    /// 元の画素の数。
    source: u32,
    /// 画素の中心どうしを対応させるか (`PixelOffsetMode` の HighQuality と Half)。
    centred: bool,
}

impl Span {
    /// 描く先 `laid` に元の範囲 `taken` を置く対応。
    ///
    /// 描く画素は、始まり以上で、単精度で足した終わりより手前のもの (guest/gdipxf.golden)。始まりか長さが 2^24 以上か、
    /// 細かすぎて表せないか、長さが正でなければ `None`。
    #[must_use]
    pub fn new(laid: Laid, taken: Taken) -> Option<Span> {
        let start = fixed(laid.start)?;
        let length = fixed(laid.length).filter(|length| *length > 0)?;
        let end = ceiling(fixed(laid.start + laid.length)?)?;
        Some(Span { start, length, first: ceiling(start)?, end, origin: taken.origin, source: taken.length, centred: false })
    }

    /// 画素の中心どうしを対応させる描き方の対応。描く先は左上へ半画素ずれ、元の位置は `(X + 0.5 - x) × 元 / 描く長さ - 0.5` になる
    /// (guest/gdippix.golden)。
    ///
    /// # 契約
    /// - 後: 半画素手前の描く先の画素を描き、写す大きさはそのまま @proptest(sake_gdiplus_rules::paint::sample::tests::a_centred_span_maps_pixel_centres)
    #[must_use]
    pub fn centred(Laid { start, length }: Laid, taken: Taken) -> Option<Span> {
        let start = start - Real::from_bits(0x3f00_0000);
        Span::new(Laid { start, length }, taken).map(|span| Span { centred: true, ..span })
    }

    /// 中心を対応させるときの、元の位置の半画素 (16.16)。
    const fn half(self) -> i64 {
        if self.centred { ONE / 2 } else { 0 }
    }

    /// 描く画素の範囲 (始まりと次)。
    #[must_use]
    pub const fn pixels(self) -> (i64, i64) {
        (self.first, self.end)
    }

    /// 元の画素を一つずつそのまま写すか (始まりが整数で、長さが元の画素の数)。
    #[must_use]
    pub fn copies(self) -> bool {
        self.start.checked_rem_euclid(WHOLE) == Some(0) && i128::from(self.source).checked_mul(WHOLE) == Some(self.length)
    }

    /// 描く先の画素 `pixel` が描く範囲にあれば、その番号。
    fn drawn(self, pixel: u32) -> Option<i64> {
        let pixel = i64::from(pixel);
        (self.first..self.end).contains(&pixel).then_some(pixel)
    }

    /// 一画素の進み `source / length` を 16.16 に丸めた値。
    fn step(self) -> Option<i64> {
        rounded(i128::from(self.source).checked_mul(i128::from(ONE))?.checked_mul(WHOLE)?, self.length)
    }

    /// 始まりの分 `start × source / length` を 16.16 に丸めた値。
    fn lead(self) -> Option<i64> {
        rounded(self.start.checked_mul(i128::from(self.source))?.checked_mul(i128::from(ONE))?, self.length)?.checked_add(self.half())
    }

    /// 描く先の画素 `pixel` が写す、最近傍の元の画素の番号。元の外にもなる。描く先の外は `None`。
    ///
    /// 位置は画面の画素の番号に一画素の進みを掛け、始まりの分を引く。始まりが整数ならその分は掛けてから丸め
    /// (guest/gdipdl.golden)、端数があれば丸めた進みに始まりを掛けて切り捨てる (guest/gdipxf.golden)。
    #[must_use]
    pub fn nearest(self, pixel: u32) -> Option<i64> {
        let pixel = self.drawn(pixel)?;
        let step = self.step()?;
        let lead = if self.start.checked_rem_euclid(WHOLE)? == 0 { self.lead()? } else { i64::try_from(self.start.checked_mul(i128::from(step))?.checked_div_euclid(WHOLE)?).ok()?.checked_add(self.half())? };
        let position = pixel.checked_mul(step)?.checked_sub(lead)?;
        position.checked_add(ONE / 2)?.div_euclid(ONE).checked_add(i64::from(self.origin))
    }

    /// 縦の向きの、描く先の画素 `pixel` が写す最近傍の元の行。横と違って進みを先に丸めず、描く先の始まりからの距離に
    /// `source / length` を掛けた値を丸め、半分は大きい方を取る (guest/gdipvn.golden)。描く先の外は `None`。
    #[must_use]
    pub fn nearest_row(self, pixel: u32) -> Option<i64> {
        let offset = i128::from(self.drawn(pixel)?).checked_mul(WHOLE)?.checked_sub(self.start)?;
        let position = rounded(offset.checked_mul(i128::from(self.source))?.checked_mul(i128::from(ONE))?, self.length)?.checked_sub(self.half())?;
        position.checked_add(ONE / 2)?.div_euclid(ONE).checked_add(i64::from(self.origin))
    }

    /// 描く画素のどれかの最近傍の行が、元の範囲の外に出るか。
    #[must_use]
    pub fn strays(self) -> bool {
        let last = self.end.checked_sub(1).and_then(|last| u32::try_from(last).ok());
        let first = u32::try_from(self.first.max(0)).ok();
        [first, last].into_iter().any(|pixel| pixel.and_then(|pixel| self.nearest_row(pixel)).is_some_and(|row| !self.covers(row)))
    }

    /// 元の画素の番号 `index` が、元の範囲の中か。
    #[must_use]
    pub fn covers(self, index: i64) -> bool {
        index.checked_sub(i64::from(self.origin)).is_some_and(|offset| (0..i64::from(self.source)).contains(&offset))
    }

    /// 描く先の画素 `pixel` が混ぜる、隣り合う二つの元の画素と右側の重み。描く先の外は `None`。
    #[must_use]
    pub fn blend(self, pixel: u32) -> Option<Blend> {
        let position = self.drawn(pixel)?.checked_mul(self.step()?)?.checked_sub(self.lead()?)?;
        let [_, weight, ..] = position.to_le_bytes();
        Some(Blend { first: position.div_euclid(ONE).checked_add(i64::from(self.origin))?, weight })
    }
}

/// 隣り合う二つの画素の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 手前の画素の色。
    pub first: u32,
    /// 次の画素の色。
    pub next: u32,
}

/// 一つの向きで混ぜる二つの元の画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blend {
    /// 手前の画素の番号。元の外 (-1 など) もある。
    pub first: i64,
    /// 次の画素の重み (256 分のいくつ)。
    pub weight: u8,
}

impl Blend {
    /// 二つの色を、成分ごとに重みで混ぜて四捨五入した色。
    #[must_use]
    pub fn mix(self, Pair { first, next }: Pair) -> u32 {
        let weight = u32::from(self.weight);
        let mut mixed = first.to_le_bytes();
        for (to, next) in mixed.iter_mut().zip(next.to_le_bytes()) {
            let sum = u32::from(*to).saturating_mul(256_u32.saturating_sub(weight)).saturating_add(u32::from(next).saturating_mul(weight)).saturating_add(128);
            let [_, value, ..] = sum.to_le_bytes();
            *to = value;
        }
        u32::from_le_bytes(mixed)
    }
}

/// 長方形 (x, y, 幅, 高さ) の四つが整数なら、その整数。
#[must_use]
pub fn whole_rect(rect: [Real; 4]) -> Option<[i32; 4]> {
    let whole = |value: Real| {
        let near = value.to_int().cast_signed();
        Real::from_int(near).equals(value).then_some(near)
    };
    let [left, top, width, height] = rect;
    Some([whole(left)?, whole(top)?, whole(width)?, whole(height)?])
}
