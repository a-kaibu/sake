//! 双三次の補間 (`InterpolationModeBicubic`) で絵を伸び縮みさせる時の、描く先の画素の元の位置と、周りの 16 画素の
//! 混ぜ方 (guest/gdipbc.golden)。Catmull-Rom の曲線を、位相を 64 段に切り捨てて使う。

#[cfg(test)]
mod tests;

use crate::paint::turned::Spot;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};

use crate::paint::sample::Boxed;
use crate::paint::turned::Source;

/// 固定小数点 16.16 の 1。
const ONE: i64 = 0x1_0000;

/// `over / under` (正の `under`、0 以上の `over`) を、半分は大きい方へ丸めた整数。
fn rounded(over: i64, under: i64) -> Option<i64> {
    over.checked_mul(2)?.checked_add(under)?.checked_div(under.checked_mul(2)?)
}

/// `value` を 2 の `bits` 乗で割り、半分は 0 から遠い方へ丸めた整数。
const fn rounded_away(value: i32, bits: u32) -> i32 {
    let half = 1_u32.wrapping_shl(bits.wrapping_sub(1));
    let size = value.unsigned_abs().saturating_add(half).wrapping_shr(bits).cast_signed();
    if value < 0 { size.saturating_neg() } else { size }
}

/// 位相 `phase` (0 から 63) の、手前の二つ目から奥の二つ目までの画素の重み (2 の 14 乗分のいくつ)。
///
/// Catmull-Rom の重みを 16.16 に丸め、さらに 4 で割って丸める。
///
/// # 契約
/// - 後: 位相 0 は二つ目の画素だけ @proptest(sake_gdiplus_rules::paint::cubic::tests::phase_zero_takes_the_second_pixel)
fn weights(phase: u8) -> [i32; 4] {
    let p = i32::from(phase & 63);
    let (square, cube) = (p.saturating_mul(p), p.saturating_mul(p).saturating_mul(p));
    let squared = |times: i32| square.saturating_mul(64).saturating_mul(times);
    let linear = |times: i32| p.saturating_mul(4096).saturating_mul(times);
    // 2 × 64³ 倍した重み。65536 倍すると 8 分の 1 になる。
    let exact = [
        squared(2).saturating_sub(cube).saturating_sub(linear(1)),
        cube.saturating_mul(3).saturating_sub(squared(5)).saturating_add(524_288),
        squared(4).saturating_sub(cube.saturating_mul(3)).saturating_add(linear(1)),
        cube.saturating_sub(squared(1)),
    ];
    exact.map(|value| rounded_away(rounded_away(value, 3), 2))
}

/// 一つの向きに並ぶ四つの画素を、位相 `phase` で混ぜた色。成分ごとに、32 倍して重みを掛けた上位を足して丸め、
/// 色の成分は不透明度を超えない。
fn blend(pixels: [u32; 4], phase: u8) -> u32 {
    let weights = weights(phase);
    let channels = pixels.map(u32::to_le_bytes);
    let mut mixed = [0_u8; 4];
    for (channel, to) in mixed.iter_mut().enumerate() {
        let sum = channels.iter().zip(weights).fold(4_i32, |sum, (bytes, weight)| {
            let value = bytes.get(channel).map(|byte| i32::from(*byte)).absent(Absent::PastEnd, 0);
            sum.saturating_add(value.saturating_mul(32).saturating_mul(weight).div_euclid(0x1_0000))
        });
        let [low, ..] = sum.div_euclid(8).clamp(0, 255).to_le_bytes();
        *to = low;
    }
    let [blue, green, red, alpha] = mixed;
    u32::from_le_bytes([blue.min(alpha), green.min(alpha), red.min(alpha), alpha])
}

/// 元の一つの向きの位置 (16.16) の、整数部と位相。
const fn split(position: i64) -> (i64, u8) {
    let [_, phase, ..] = position.to_le_bytes();
    (position.div_euclid(ONE), phase >> 2)
}

/// 整数で指定した描く先に伸び縮みさせて置く絵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cubic {
    /// 描く先 (装置の画素)。
    pub dest: Boxed,
    /// 元の絵の大きさ。
    pub source: Size<u32>,
}

/// 一行の描き始め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// 描く最初の列の位置 (16.16)。
    start: i64,
    /// 一画素の進み (16.16)。
    step: i64,
    /// 描く最初の列。
    left: i64,
    /// 元の行の位置 (16.16)。
    down: i64,
}

impl Cubic {
    /// `first` の行の描き始め。描く先の外の行や、大きさの無い描く先は `None`。
    ///
    /// 横は、行で最初に描く画素 (`first` の列。切り抜きより右で、絵の左端より後ろ) の位置を丸め、丸めた進みを足す。
    /// 縦は行ごとに丸める。
    ///
    /// # 契約
    /// - 後: 上の説明の位置 @proptest(sake_gdiplus_rules::paint::cubic::tests::an_unscaled_picture_is_copied)
    #[must_use]
    pub fn row(&self, first: Point<u32>) -> Option<Row> {
        let Boxed { x, y: top, width, height } = self.dest;
        let (wide, high) = (i64::from(width), i64::from(height));
        let below = i64::from(first.y).checked_sub(i64::from(top))?;
        if wide <= 0 || below < 0 || below >= high {
            return None;
        }
        let left = i64::from(x).max(i64::from(first.x));
        let (across, down) = (i64::from(self.source.width).checked_mul(ONE)?, i64::from(self.source.height).checked_mul(ONE)?);
        Some(Row {
            start: rounded(left.checked_sub(i64::from(x))?.checked_mul(across)?, wide)?,
            step: rounded(across, wide)?,
            left,
            down: rounded(below.checked_mul(down)?, high)?,
        })
    }
}

impl Row {
    /// 列 `x` の画素の色を、周りの画素の色を `color` に聞いて作る。縦の四つを先に混ぜる。描き始めより左は 0。
    ///
    /// # 契約
    /// - 拒む: `color` の失敗
    /// - 後: 上の説明の色 @test(sake::guests gdipbc::the_default_host_matches_windows)
    pub fn color<E>(&self, x: u32, color: impl FnMut(Source) -> Result<u32, E>) -> Result<u32, E> {
        let position = i64::from(x).checked_sub(self.left).filter(|along| *along >= 0).and_then(|along| along.checked_mul(self.step)?.checked_add(self.start));
        let Some(position) = position else { return Ok(0) };
        sampled(Spot { across: position, down: self.down }, color)
    }
}

/// 元の位置 `at` の周りの 16 画素を混ぜた色。縦の四つを先に混ぜる。
///
/// # 契約
/// - 拒む: `color` の失敗
/// - 後: 上の説明の色 @proptest(sake_gdiplus_rules::paint::cubic::tests::whole_positions_take_their_pixel)
pub fn sampled<E>(at: Spot, mut color: impl FnMut(Source) -> Result<u32, E>) -> Result<u32, E> {
    let ((column, along), (row, below_phase)) = (split(at.across), split(at.down));
    let mut columns = [0; 4];
    for (to, step) in columns.iter_mut().zip(-1..) {
        let mut pixels = [0; 4];
        for (pixel, below) in pixels.iter_mut().zip(-1..) {
            *pixel = color(Source { column: column.saturating_add(step), row: row.saturating_add(below) })?;
        }
        *to = blend(pixels, below_phase);
    }
    Ok(blend(columns, along))
}
