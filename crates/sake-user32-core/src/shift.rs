//! ScrollWindow・ScrollWindowEx が動かす画素と、描き直しの要る所 (Windows 実機 guest/scrollwin.golden)。座標はウィンドウのクライアント。
//!
//! - 元は、部分の長方形 (無ければクライアントの全体) と切り抜き (同じ) の重なり。先は、元をずらして切り抜きに狭めた所。
//! - 更新の領域の点は、写さず (元にあっても)、書かない (先にあっても)。
//! - 描き直しの要る所は、元と、部分の長方形をずらして切り抜きに狭めた所のうち、写した画素が入らなかった点。動かす量が 0 なら何も無い。

use sake_num::{Absent, OrAbsent};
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

/// クライアント `client` の中身を `by` だけ動かす。`part` は動かす部分、`clip` は書いてよい所、`dirty` は前の更新の領域。
///
/// # 契約
/// - 後: `by` が (0, 0) なら何もしない。書く点は切り抜きとクライアントの中にあり、その点も元の点も `dirty` に無い。書く点と描き直しの要る点は重ならず、元の点は全てどちらかに入る @test(a_scroll_copies_or_repaints_every_source_point) @test(sake::guests scrollwin::the_default_host_matches_windows)
#[must_use]
pub fn scrolled(client: Area, part: Option<Area>, clip: Option<Area>, by: Point<i64>, dirty: &Region) -> Scrolled {
    if by == (Point { x: 0, y: 0 }) {
        return Scrolled::default();
    }
    let within = |area: Option<Area>| area.map(|area| client.intersect(area)).absent(Absent::Omitted, client);
    let (part, clip) = (within(part), within(clip));
    let source = part.intersect(clip);
    let landing = source.shift(by).intersect(clip);
    let copy = combine_scanline(Region::rect(landing).areas(), dirty.areas(), Mode::Diff);
    let copy = combine_scanline(copy.areas(), dirty.offset(by).areas(), Mode::Diff);
    let touched = combine_scanline(Region::rect(source).areas(), Region::rect(part.shift(by).intersect(clip)).areas(), Mode::Or);
    let changed = combine_scanline(touched.areas(), copy.areas(), Mode::Diff);
    Scrolled { copy, changed }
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
