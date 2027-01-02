//! ScrollWindow・ScrollWindowEx が動かす画素と、描き直しの要る所 (Windows 実機 guest/scrollwin.golden)。座標はウィンドウのクライアント。
//!
//! - 見える所は、ウィンドウのクライアントから、子なら親のクライアントの外を除いた所 (guest/scrollkid.golden)。
//! - 元は、見える所と部分の長方形と切り抜きの重なり。先は、元をずらして切り抜きと見える所に狭めた所。
//! - 更新の領域の点は、写さず (元にあっても)、書かない (先にあっても)。
//! - 描き直しの要る所は、元と、部分の長方形をずらして切り抜きに狭めた所のうち、写した画素が入らなかった点。動かす量が 0 なら何も無い。

use sake_num::{Absent, Clamped, OrAbsent};
use sake_geom::Rect;
use sake_raster::geom::Point;
use sake_raster::gdi::region::{Area, Mode, Region, combine_scanline};

#[cfg(test)]
mod tests;

/// 一度のスクロールが画素と更新の領域にすること。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scrolled {
    /// 画素を書く所。書く画素は、この点から動かす量を引いた点の画素。
    pub copy: Region,
    /// 描き直しの要る所 (ScrollWindowEx の返す領域)。
    pub changed: Region,
}

/// 子のウィンドウの見える所を決める、画面の座標の長方形。
#[derive(Clone, Copy, Debug)]
pub struct Clipping {
    /// 子のクライアント。
    pub client: Rect<i32>,
    /// 親のクライアント。
    pub parent: Rect<i32>,
}

impl Clipping {
    /// 子のクライアントの座標の見える所。
    ///
    /// # 契約
    /// - 後: 子と親のクライアントの重なりの点 @test(a_visible_part_leaves_out_the_parent_edge) @test(sake::guests scrollkid::the_default_host_matches_windows)
    #[must_use]
    pub fn visible(self) -> Region {
        let origin = Point { x: i64::from(self.client.left), y: i64::from(self.client.top) };
        let local = |rect: Rect<i32>| {
            Area { left: i64::from(rect.left), top: i64::from(rect.top), right: i64::from(rect.right), bottom: i64::from(rect.bottom) }
                .shift(Point { x: origin.x.saturating_neg(), y: origin.y.saturating_neg() })
        };
        Region::rect(local(self.client).intersect(local(self.parent)))
    }
}

/// 見える所が `visible` のウィンドウの中身を `by` だけ動かす。`part` は動かす部分、`clip` は書いてよい所、`dirty` は前の更新の領域。
///
/// # 契約
/// - 後: `by` が (0, 0) なら何もしない。書く点は切り抜きと見える所の中にあり、その点も元の点も `dirty` に無い。書く点と描き直しの要る点は重ならず、元の点は全てどちらかに入る @test(a_scroll_copies_or_repaints_every_source_point) @test(sake::guests scrollwin::the_default_host_matches_windows) @test(sake::guests scrollkid::the_default_host_matches_windows)
#[must_use]
pub fn scrolled(visible: &Region, part: Option<Area>, clip: Option<Area>, by: Point<i64>, dirty: &Region) -> Scrolled {
    if by == (Point { x: 0, y: 0 }) {
        return Scrolled::default();
    }
    let within = |region: Region, area: Option<Area>| match area {
        Some(area) => combine_scanline(region.areas(), Region::rect(area).areas(), Mode::And),
        None => region,
    };
    let part = within(visible.clone(), part);
    let source = within(part.clone(), clip);
    let landing = combine_scanline(within(source.offset(by), clip).areas(), visible.areas(), Mode::And);
    let copy = combine_scanline(landing.areas(), dirty.areas(), Mode::Diff);
    let copy = combine_scanline(copy.areas(), dirty.offset(by).areas(), Mode::Diff);
    let moved = combine_scanline(within(part.offset(by), clip).areas(), visible.areas(), Mode::And);
    let touched = combine_scanline(source.areas(), moved.areas(), Mode::Or);
    let changed = combine_scanline(touched.areas(), copy.areas(), Mode::Diff);
    Scrolled { copy, changed }
}

/// 画面の座標の `client` の中の、クライアントの座標の所 `part` を画面の座標にする。
///
/// # 契約
/// - 後: 左上を足した長方形 @test(a_part_moves_with_its_client)
#[must_use]
pub fn part_on_screen(client: Rect<i32>, part: Area) -> Rect<i32> {
    let across = |x: i64| client.left.saturating_add(i32::clamped(x));
    let down = |y: i64| client.top.saturating_add(i32::clamped(y));
    Rect { left: across(part.left), top: down(part.top), right: across(part.right), bottom: down(part.bottom) }
}

/// 32 ビットの画素の面の幅 (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stride(pub u32);

/// 幅 `width` の面 `canvas` で、`copy` の各点へ、そこから `by` を引いた点の画素を写す。面の外の点は写さない。
///
/// # 契約
/// - 後: `copy` の点は写す前の面の画素、他は変わらない @test(copied_pixels_come_from_the_source) @test(sake::guests scrollwin::the_default_host_matches_windows)
pub fn copy_within(canvas: &mut [u8], Stride(width): Stride, copy: &Region, by: Point<i64>) {
    let before = canvas.to_vec();
    let stride = i64::from(width).saturating_mul(4);
    let offset = |x: i64, y: i64| usize::try_from(y.saturating_mul(stride).saturating_add(x.saturating_mul(4))).ok();
    let rows = i64::try_from(before.len()).ok().and_then(|bytes| bytes.checked_div(stride)).absent(Absent::Empty, 0);
    let surface = Area { left: 0, top: 0, right: i64::from(width), bottom: rows };
    for area in copy.areas() {
        // 写す先も元も面の中にある点だけに狭める (行の端を越えた元は隣の行の画素になる)。
        let area = area.intersect(surface).intersect(surface.shift(by));
        let Ok(length) = usize::try_from(area.right.saturating_sub(area.left).saturating_mul(4)) else { continue };
        for y in area.top..area.bottom {
            let from = offset(area.left.saturating_sub(by.x), y.saturating_sub(by.y)).and_then(|start| before.get(start..start.checked_add(length)?));
            let to = offset(area.left, y).and_then(|start| canvas.get_mut(start..start.checked_add(length)?));
            if let (Some(from), Some(to)) = (from, to) {
                to.copy_from_slice(from);
            }
        }
    }
}
