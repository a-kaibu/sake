//! Direct3D 8 と 9 の Present に共通の、矩形の切り落としと、引き伸ばし。横と縦は別々に決まるので、一本の軸ずつ扱う。
//!
//! 引き伸ばしの位置は 16.16 の固定小数点で、行き先の左端の画素の中心の位置を一度だけ丸めて求め、そこから丸めた歩幅を足していく。画素は縦、横の順に
//! 8 ビットの重みで混ぜる (guest/d3d8flip.golden・d3d9present.golden の Windows の画素と一致する式)。

#[cfg(test)]
mod tests;

use sake_num::{Absent, Clamped, OrAbsent, host_len};
use sake_raster::geom::Size;
use sake_winapi::guest::Va;

/// 固定小数点の 1。
const ONE: i64 = 0x1_0000;
/// 固定小数点の小数の部分。
const FRACTION: i64 = 0xFFFF;

/// 一本の軸の区間 [`start`, `end`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 初めの位置。
    pub start: i64,
    /// 終わりの次の位置。
    pub end: i64,
}

impl Span {
    /// 長さ。逆向きの区間は 0 以下。
    ///
    /// # 契約
    /// - 後: `end - start` @test(tests::clipped_ends_follow_the_ratio)
    #[must_use]
    pub const fn len(self) -> i64 {
        self.end.saturating_sub(self.start)
    }

    /// 長さが 0 以下か。
    ///
    /// # 契約
    /// - 後: [`Span::len`] が 0 以下なら真 @test(tests::clipped_ends_follow_the_ratio)
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len() <= 0
    }
}

/// 一本の軸の、裏の面の区間とそれを映す窓の区間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    /// 裏の面の区間。
    pub from: Span,
    /// 窓の区間。
    pub to: Span,
}

/// Present の矩形と、その大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Presented {
    /// 裏の面の矩形 (RECT の語)。全体なら `None`。
    pub source: Option<[i32; 4]>,
    /// 窓の矩形 (RECT の語)。全体なら `None`。
    pub target: Option<[i32; 4]>,
    /// 裏の面の大きさ。
    pub surface: Size<u32>,
    /// 窓の描く所の大きさ。
    pub client: Size<u32>,
}

impl Presented {
    /// 横と縦の、(裏の面の区間, 窓の区間)。無い矩形は全体。
    ///
    /// # 契約
    /// - 後: 矩形の左右が横、上下が縦 @test(tests::same_size_copies)
    #[must_use]
    pub fn axes(self) -> (Axis, Axis) {
        let spans = |rect: [i32; 4]| {
            let [left, top, right, bottom] = rect.map(i64::from);
            (Span { start: left, end: right }, Span { start: top, end: bottom })
        };
        let whole = |Size { width, height }: Size<u32>| (Span { start: 0, end: i64::from(width) }, Span { start: 0, end: i64::from(height) });
        let given = |rect: Option<[i32; 4]>, size| rect.map(spans).absent_with(Absent::Omitted, || whole(size));
        let (from_across, from_down) = given(self.source, self.surface);
        let (to_across, to_down) = given(self.target, self.client);
        (Axis { from: from_across, to: to_across }, Axis { from: from_down, to: to_down })
    }
}

/// 番地 `at` の矩形 (左・上・右・下の語)。0 なら `None`。語は `read` で読む。
///
/// # 契約
/// - 拒む: `read` が拒めばその誤り
/// - 後: 0 でなければ読んだ 4 語 @test(tests::only_a_given_rectangle_is_read)
///
/// # Errors
/// `read` が拒む。
pub fn rectangle<E>(at: Va, read: impl FnOnce(Va) -> Result<[u32; 4], E>) -> Result<Option<[i32; 4]>, E> {
    if at.get() == 0 {
        return Ok(None);
    }
    Ok(Some(read(at)?.map(u32::cast_signed)))
}

/// 横と縦の写し方の、裏の面と窓の (左・上・右・下)。
#[cfg(test)]
pub(crate) const fn edges((across, down): (Axis, Axis)) -> [[i64; 4]; 2] {
    [[across.from.start, down.from.start, across.from.end, down.from.end], [across.to.start, down.to.start, across.to.end, down.to.end]]
}

/// 区間を切ったときの、相手の区間の縮め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// 縮める量を切り捨てる (Direct3D 8)。
    Amount,
    /// 縮めた後の位置を 0 から遠い方へ丸める (Direct3D 9)。
    Position,
}

/// `held` を [0, `limit`) に切り、相手 `other` を切った割合だけ縮める。どちらかが空になれば `None`。
///
/// # 契約
/// - 拒む: `held` が空、または切ってどちらかが空になれば `None`
/// - 後: `held` は [0, `limit`) の中、`other` は元の区間の中 @test(tests::clipped_ends_follow_the_ratio)
#[must_use]
pub fn clip(held: Span, other: Span, limit: i64, rounding: Rounding) -> Option<(Span, Span)> {
    let length = held.len();
    if length <= 0 {
        return None;
    }
    let low = held.start.saturating_neg().clamp(0, length);
    let high = held.end.saturating_sub(limit).clamp(0, length);
    let cut = Span { start: held.start.saturating_add(low), end: held.end.saturating_sub(high) };
    let moved = Span { start: shrunk(other.start, low, other, length, rounding)?, end: shrunk(other.end, high.saturating_neg(), other, length, rounding)? };
    (!cut.is_empty() && !moved.is_empty()).then_some((cut, moved))
}

/// 相手の端 `edge` を、`amount` (内向きは始めで正、終わりで負) × 相手の長さ / `length` だけ動かす。
fn shrunk(edge: i64, amount: i64, other: Span, length: i64, rounding: Rounding) -> Option<i64> {
    if amount == 0 {
        return Some(edge);
    }
    let share = i128::from(amount).checked_mul(i128::from(other.len()))?;
    let length = i128::from(length);
    let moved = match rounding {
        Rounding::Amount => i128::from(edge).checked_add(share.checked_div(length)?)?,
        Rounding::Position => away(i128::from(edge).checked_mul(length)?.checked_add(share)?, length)?,
    };
    i64::try_from(moved).ok()
}

/// 正の `length` で割り、0 から遠い方へ丸める。
fn away(value: i128, length: i128) -> Option<i128> {
    let toward = value.checked_div(length)?;
    let rest = value.checked_rem(length)?;
    toward.checked_add(rest.signum())
}

/// 窓へ写す画素の選び方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Covered {
    /// 窓の区間の全て。
    All,
    /// 最も近い裏の面の画素が、どれかの矩形 (左・上・右・下) に入る画素だけ (Present の書き換えた領域)。
    Within(Vec<[i32; 4]>),
}

impl Covered {
    fn holds(&self, x: i64, y: i64) -> bool {
        match self {
            Covered::All => true,
            Covered::Within(rects) => rects.iter().any(|rect| {
                let [left, top, right, bottom] = rect.map(i64::from);
                left <= x && x < right && top <= y && y < bottom
            }),
        }
    }
}

/// 裏の面の画素を、窓の一部へ写す仕事。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// 裏の面の画素 (青・緑・赤・予備の 4 byte)。
    pub pixels: Vec<u8>,
    /// 裏の面の大きさ。
    pub surface: Size<u32>,
    /// 横の写し方。
    pub across: Axis,
    /// 縦の写し方。
    pub down: Axis,
    /// 窓の描く所の幅。
    pub width: u32,
    /// 写す画素。
    pub covered: Covered,
}

impl Part {
    /// 窓の画素 `into` (一行 `width` 画素) へ書く。予備の byte は 0 にする。
    ///
    /// # 契約
    /// - 後: 窓の区間のうち `covered` の画素だけが変わる @test(tests::paint_matches_each_pixel) @test(sake::guests d3d8flip::the_default_host_matches_windows) @test(sake::guests d3d9present::the_default_host_matches_windows)
    pub fn paint(&self, into: &mut [u8]) {
        let pitch = |width: u32| host_len(width).saturating_mul(4).max(4);
        let (columns, rows) = (samples(self.across, self.surface.width), samples(self.down, self.surface.height));
        let pixel = |x: usize, y: usize| -> [u8; 4] {
            let at = y.saturating_mul(pitch(self.surface.width)).saturating_add(x.saturating_mul(4));
            self.pixels.get(at..).and_then(|rest| rest.first_chunk()).copied().absent_default(Absent::PastEnd)
        };
        let (left, top) = (usize::clamped(self.across.to.start), usize::clamped(self.down.to.start));
        for (row, down) in into.chunks_exact_mut(pitch(self.width)).skip(top).zip(&rows) {
            for (target, across) in row.as_chunks_mut::<4>().0.iter_mut().skip(left).zip(&columns) {
                if !self.covered.holds(across.nearest, down.nearest) {
                    continue;
                }
                let [a, b, c, d] = [pixel(across.first, down.first), pixel(across.second, down.first), pixel(across.first, down.second), pixel(across.second, down.second)];
                let channel = |k: usize| {
                    let at = |p: [u8; 4]| p.get(k).copied().absent(Absent::PastEnd, 0);
                    mix(mix(at(a), at(c), down.weight), mix(at(b), at(d), down.weight), across.weight)
                };
                *target = [channel(0), channel(1), channel(2), 0];
            }
        }
    }
}

/// 窓の画素 1 つが混ぜる裏の面の二つの画素と、後の方の重み (0 から 256)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    /// 前の画素の位置。
    first: usize,
    /// 後の画素の位置。
    second: usize,
    /// 後の画素の重み。
    weight: u32,
    /// 最も近い画素の位置 (面の外もそのまま)。
    nearest: i64,
}

/// 軸 `axis` の窓の区間の画素ごとの混ぜ方。`size` は裏の面の長さで、面の外の位置は端の画素にする。
fn samples(axis: Axis, size: u32) -> Vec<Sample> {
    let (length, count) = (axis.from.len(), axis.to.len());
    let twice = count.saturating_mul(2);
    let scaled = length.saturating_mul(ONE);
    let (Some(step), Some(half)) = (scaled.saturating_mul(2).saturating_add(count).checked_div(twice), scaled.saturating_add(count).checked_div(twice)) else {
        return Vec::new();
    };
    let start = axis.from.start.saturating_mul(ONE).saturating_add(half).saturating_sub(ONE >> 1);
    let last = i64::from(size).saturating_sub(1).max(0);
    let held = |place: i64| usize::clamped(place.clamp(0, last));
    (0..count)
        .map(|at| {
            let place = start.saturating_add(at.saturating_mul(step));
            let index = place >> 16;
            let weight = u32::clamped((place & FRACTION).saturating_add(0x80) >> 8);
            Sample { first: held(index), second: held(index.saturating_add(1)), weight, nearest: place.saturating_add(ONE >> 1) >> 16 }
        })
        .collect()
}

/// 二つの値を重み `weight` (0 から 256) で混ぜる。
fn mix(first: u8, second: u8, weight: u32) -> u8 {
    let weight = weight.min(256);
    let sum = u32::from(first).saturating_mul(256_u32.saturating_sub(weight)).saturating_add(u32::from(second).saturating_mul(weight));
    u8::clamped(sum.saturating_add(128) >> 8)
}
