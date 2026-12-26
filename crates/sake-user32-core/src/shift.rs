//! ScrollWindow・ScrollWindowEx が動かす画素と、描き直しの要る所 (Windows 実機 guest/scrollwin.golden)。座標はウィンドウのクライアント。
//!
//! - 元は、部分の長方形 (無ければクライアントの全体) と切り抜き (同じ) の重なり。先は、元をずらして切り抜きに狭めた所。
//! - 更新の領域の点は、写さず (元にあっても)、書かない (先にあっても)。
//! - 描き直しの要る所は、元と、部分の長方形をずらして切り抜きに狭めた所のうち、写した画素が入らなかった点。動かす量が 0 なら何も無い。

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
pub fn scrolled(client: Area, part: Option<Area>, clip: Option<Area>, by: (i64, i64), dirty: &Region) -> Scrolled {
    let (dx, dy) = by;
    if by == (0, 0) {
        return Scrolled::default();
    }
    let within = |area: Option<Area>| area.map_or(client, |area| client.intersect(area));
    let (part, clip) = (within(part), within(clip));
    let source = part.intersect(clip);
    let landing = source.shift(Point { x: dx, y: dy }).intersect(clip);
    let copy = combine_scanline(Region::rect(landing).areas(), dirty.areas(), Mode::Diff);
    let copy = combine_scanline(copy.areas(), dirty.offset(Point { x: dx, y: dy }).areas(), Mode::Diff);
    let touched = combine_scanline(Region::rect(source).areas(), Region::rect(part.shift(Point { x: dx, y: dy }).intersect(clip)).areas(), Mode::Or);
    let changed = combine_scanline(touched.areas(), copy.areas(), Mode::Diff);
    Scrolled { copy, changed }
}
