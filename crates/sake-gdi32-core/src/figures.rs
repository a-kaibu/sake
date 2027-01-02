//! 図形の関数の、引数の受け付けと座標の判断。

use sake_geom::{Point, Size};
use sake_num::{Absent, Clamped as _, OrAbsent, host_len};
use sake_raster::gdi::region::{Area, Mode, Region, combine_scanline};
use sake_winapi::guest::Va;

use crate::cases::Gdi32Case;

#[cfg(test)]
mod tests;

/// 描く先の座標 (16 分の 1 画素) の点。
pub type Sixteenths = (i64, i64);

/// Rectangle の中の塗る範囲。右と下の端は含まず、枠があれば左と上も一つ内側 (PS_NULL では `[l, r-1) × [t, b-1)` まで広がる。
/// kikizake lines-32 の rect-nopen と random 系列)。
#[must_use]
pub const fn box_interior(area: Area, framed: bool) -> Area {
    let inset = if framed { 1 } else { 0 };
    Area { left: area.left.saturating_add(inset), top: area.top.saturating_add(inset), right: area.right.saturating_sub(1), bottom: area.bottom.saturating_sub(1) }
}

/// 論理の矩形の枠 (FrameRect) の 4 つの 1 画素の帯: 上、下、左、右。端の一つ内側が 64 ビットを越えれば `None`。高さが 2 に
/// 満たない矩形の左右の帯は、上の一つ下と下の一つ上の間を小さい側から塗る (高さ 0 なら 2 行。CI の Windows の guest/gmadv.golden の
/// frame.thin)。
#[must_use]
pub fn frame_strips(Area { left, top, right, bottom }: Area) -> Option<[Area; 4]> {
    let (below, above) = (top.checked_add(1)?, bottom.checked_sub(1)?);
    let (from, to) = (below.min(above), below.max(above));
    Some([
        Area { left, top, right, bottom: below },
        Area { left, top: above, right, bottom },
        Area { left, top: from, right: left.checked_add(1)?, bottom: to },
        Area { left: right.checked_sub(1)?, top: from, right, bottom: to },
    ])
}

/// GetClipBox が書く RECT の 16 バイト: 装置の矩形 `bounds` (無ければ全て 0) を原点 `origin` だけ戻した論理の矩形 (32 ビットの端で止める)。
#[must_use]
pub fn clip_box_bytes(bounds: Option<Area>, origin: Point<i64>) -> [u8; 16] {
    let area = bounds.map(|area| area.shift(sake_raster::geom::Point { x: origin.x.saturating_neg(), y: origin.y.saturating_neg() })).absent(Absent::Empty, Area { left: 0, top: 0, right: 0, bottom: 0 });
    let mut bytes = [0; 16];
    let (slots, _) = bytes.as_chunks_mut::<4>();
    for (slot, value) in slots.iter_mut().zip([area.left, area.top, area.right, area.bottom]) {
        *slot = i32::clamped(value).to_le_bytes();
    }
    bytes
}

/// PolyBezier の点の数か (3n+1 で 4 以上。gdipoly.golden の bez.few と bez.odd)。
#[must_use]
pub const fn bezier_count_fits(count: u32) -> bool {
    count >= 4 && count.saturating_sub(1).is_multiple_of(3)
}

/// PolyBezierTo の点の数か (3 の倍数で 3 以上。gdipoly.golden の bezto.few)。
#[must_use]
pub const fn bezier_to_count_fits(count: u32) -> bool {
    count >= 3 && count.is_multiple_of(3)
}

/// 3 つずつ使う点の列で、最後に使う点の番号。3 つに満たなければ `None`。
#[must_use]
pub const fn last_used_point(count: u32) -> Option<u32> {
    (count / 3).saturating_mul(3).checked_sub(1)
}

/// 折れ線や多角形の `lines` 個の点の数の並びのバイト数。ホストの大きさを越えれば `None`。
#[must_use]
pub fn count_bytes(lines: u32) -> Option<usize> {
    host_len(lines).checked_mul(4)
}

/// 点の数の並び `counts` の `index` 番目の番地。32 ビットを越えれば `None`。
#[must_use]
pub fn count_address(counts: Va, index: u32) -> Option<Va> {
    counts.get().checked_add(index.checked_mul(4)?).map(Va::new)
}

/// PolyPolygon の頂点の総数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vertices(pub u32);

impl Vertices {
    /// 頂点の数が `count` の多角形を足した総数。
    ///
    /// # Errors
    ///
    /// 2 より少ない頂点の多角形と、32 ビットを越える総数。
    pub fn with_polygon(self, count: u32) -> Result<Self, Gdi32Case> {
        if count < 2 {
            return Err(Gdi32Case::PolygonUnderTwoVertices);
        }
        self.0.checked_add(count).map(Self).ok_or(Gdi32Case::TooManyVertices)
    }
}

/// 点の列を、多角形ごとの頂点の数で順に分ける。
#[must_use]
pub fn split_loops<T: Copy>(points: &[T], counts: &[u32]) -> Vec<Vec<T>> {
    let mut loops = Vec::new();
    let mut at = 0usize;
    for &count in counts {
        let len = usize::clamped(count);
        loops.push(points.iter().skip(at).take(len).copied().collect());
        at = at.saturating_add(len);
    }
    loops
}

/// 領域 `region` の、左右 `w`・上下 `h` の太さの縁: 領域の点で、左右 `w`・上下 `h` 以内に領域の外の点があるもの。どちらかが負なら空
/// (guest/patshape.golden)。
#[must_use]
pub fn frame_of(region: &Region, Size { width: w, height: h }: Size<i64>) -> Region {
    let Some(bounds) = region.bounds() else { return Region::default() };
    if w < 0 || h < 0 {
        return Region::default();
    }
    let grown = |area: &Area, w: i64, h: i64| Area {
        left: area.left.saturating_sub(w),
        top: area.top.saturating_sub(h),
        right: area.right.saturating_add(w),
        bottom: area.bottom.saturating_add(h),
    };
    let outside = combine_scanline(&[grown(&bounds, 1, 1)], region.areas(), Mode::Diff);
    let near: Vec<Area> = outside.areas().iter().map(|area| grown(area, w, h)).collect();
    let near = combine_scanline(&near, &[], Mode::Or);
    combine_scanline(region.areas(), near.areas(), Mode::And)
}

/// 描く先の座標の点 `landed` を、原点 `by` (画素) だけ戻して DC の装置の座標にする。
#[must_use]
pub fn device_position(landed: Sixteenths, by: Point<i32>) -> Sixteenths {
    let back = |at: i64, by: i32| at.saturating_sub(i64::from(by).saturating_mul(16));
    (back(landed.0, by.x), back(landed.1, by.y))
}

/// 中心 `center`・半径 `radius` の円の四つの端が、16 分の 1 画素にして 32 ビットに入るか。
#[must_use]
pub fn arc_fits(center: Point<i64>, radius: i64) -> bool {
    [center.x.saturating_sub(radius), center.x.saturating_add(radius), center.y.saturating_sub(radius), center.y.saturating_add(radius)]
        .iter()
        .all(|edge| i32::try_from(edge.saturating_mul(16)).is_ok())
}

/// 行の並びを読む面の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rowed {
    /// 高さ。
    pub height: u32,
    /// 画素が上の行から並ぶか。
    pub top_down: bool,
}

impl Rowed {
    /// 上から数えた行の範囲 `rows` の面の中の部分。画素が下の行から並ぶ面では裏返した範囲と、裏返したか。
    #[must_use]
    pub fn memory_rows(self, rows: core::ops::Range<u32>) -> (core::ops::Range<u32>, bool) {
        let (start, end) = (rows.start.min(self.height), rows.end.min(self.height));
        if self.top_down { (start..end, false) } else { (self.height.saturating_sub(end)..self.height.saturating_sub(start), true) }
    }
}

/// 転送先の矩形と転送元の矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 転送先の矩形。
    pub to: Area,
    /// 転送元の矩形。
    pub from: Area,
}

impl Pair {
    /// 転送元の矩形の左上の、転送先の矩形の左上からのずれ。
    #[must_use]
    pub const fn offset(self) -> (i64, i64) {
        (self.from.left.saturating_sub(self.to.left), self.from.top.saturating_sub(self.to.top))
    }
}

/// 矩形を `by` だけ戻した矩形。
#[must_use]
pub const fn moved_back(area: Area, by: Point<i64>) -> Area {
    Area { left: area.left.saturating_sub(by.x), top: area.top.saturating_sub(by.y), right: area.right.saturating_sub(by.x), bottom: area.bottom.saturating_sub(by.y) }
}
