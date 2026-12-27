//! DC の描画先の、結び付けた長方形と DC の面の重なりと、その間の画素の写し (guest/d2ddc.golden)。

use sake_geom::{Point, Rect, Size};
use sake_mem::guest::host_len;
use sake_num::{Absent, OrAbsent as _};
use sake_vector::image::Image;

#[cfg(test)]
mod tests;

/// 結び付けた長方形の、描く画素の左上と幅と高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound {
    /// 左上の点 (DC の論理の座標)。
    pub origin: Point<i32>,
    /// 幅と高さ。
    pub pixels: Size<u32>,
}

/// BindDC の長方形。左右や上下が逆の長方形は、向きを直したものと同じ。
///
/// # 契約
/// - 後: 左上は小さい方の端、幅と高さは端の差の大きさ
#[must_use]
pub fn bound(Rect { left, top, right, bottom }: Rect<i32>) -> Bound {
    Bound { origin: Point { x: left.min(right), y: top.min(bottom) }, pixels: Size { width: left.abs_diff(right), height: top.abs_diff(bottom) } }
}

/// 面の一つの向きの、描く画素を置く所。
#[derive(Clone, Copy, Debug)]
pub struct Side {
    /// 描く画素の始めの、DC の論理の座標。
    pub origin: i32,
    /// 論理の座標に足して装置の座標にする量。
    pub moved: i64,
    /// 描く画素の数。
    pub length: u32,
    /// 面の画素の数。
    pub surface: u32,
}

/// 面の一つの向きの、重なる画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlap {
    /// 面の中の始めの番号。
    pub surface: u32,
    /// 描く画素の中の始めの番号。
    pub target: u32,
    /// 重なる画素の数。
    pub count: u32,
}

/// 面と描く画素の重なり。
///
/// # 契約
/// - 後: 重なる画素は面の中で、描く画素の中。重ならなければ数は 0
#[must_use]
pub fn overlap(Side { origin, moved, length, surface }: Side) -> Overlap {
    let origin = i64::from(origin).saturating_add(moved);
    let end = origin.saturating_add(i64::from(length)).clamp(0, i64::from(surface));
    let start = origin.clamp(0, i64::from(surface));
    let narrowed = |value: i64| match u32::try_from(value) {
        Ok(value) => value,
        Err(core::num::TryFromIntError { .. }) => u32::MAX,
    };
    let count = narrowed(end.saturating_sub(start).max(0));
    let target = if count == 0 { 0 } else { narrowed(start.saturating_sub(origin)) };
    Overlap { surface: narrowed(start), target, count }
}

/// DC の面と描く画素の重なり。
#[derive(Clone, Copy, Debug)]
pub struct Shared {
    /// 横の重なり。
    pub across: Overlap,
    /// 縦の重なり。
    pub down: Overlap,
    /// 面の幅。
    pub width: u32,
}

impl Shared {
    /// 重なる画素が無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.across.count == 0 || self.down.count == 0
    }

    /// 重なる、面の行。
    ///
    /// # 契約
    /// - 後: 重なりの行の番号
    #[must_use]
    pub const fn rows(&self) -> core::ops::Range<u32> {
        self.down.surface..self.down.surface.saturating_add(self.down.count)
    }

    /// 面の行 [`Shared::rows`] の画素 `values` (幅の長さの行の並び) のうち重なる画素を、描く画素 `image` に写す。
    ///
    /// # 契約
    /// - 後: 重なる画素は面の画素、他の画素は元のまま
    pub fn load(&self, image: &mut Image, values: &[u32]) {
        for (at, row) in (self.down.target..).zip(values.chunks_exact(host_len(self.width))) {
            let row = row.iter().skip(host_len(self.across.surface)).take(host_len(self.across.count));
            let bytes: Vec<u8> = row.flat_map(|value| value.to_le_bytes()).collect();
            image.put_row(Point { x: self.across.target, y: at }, &bytes);
        }
    }

    /// 描く画素 `image` の重なる画素を、面の行 [`Shared::rows`] の画素 `values` の、長方形 `clips` の中に戻す。
    ///
    /// # 契約
    /// - 後: 長方形の中の重なる画素は描く画素、他の画素は元のまま
    pub fn store(&self, image: &Image, values: &mut [u32], clips: &[Rect<i64>]) {
        for ((at, surface), line) in (self.down.target..).zip(self.down.surface..).zip(values.chunks_exact_mut(host_len(self.width))) {
            let drawn = image.row(Point { x: self.across.target, y: at }, self.across.count).absent(Absent::PastEnd, &[]);
            for ((value, column), pixel) in line.iter_mut().skip(host_len(self.across.surface)).zip(self.across.surface..).zip(drawn.as_chunks::<4>().0) {
                let point = Point { x: i64::from(column), y: i64::from(surface) };
                if covered(clips, point) {
                    *value = u32::from_le_bytes(*pixel);
                }
            }
        }
    }
}

/// 点 `point` が長方形 `clips` のどれかの中にあるか。右と下の端は入らない。
#[must_use]
pub fn covered(clips: &[Rect<i64>], point: Point<i64>) -> bool {
    clips.iter().any(|clip| clip.left <= point.x && point.x < clip.right && clip.top <= point.y && point.y < clip.bottom)
}
