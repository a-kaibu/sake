//! 棒 (スクロールバー) の絵の形: つまみの長さと、地とつまみと矢印の塗り。大きさと色は Windows 実機 (wizard の golden) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_raster::color::Rgb;
use sake_raster::gdi::region::Area;

use crate::scroll::{Memory, Range};
use crate::styles::{WS_BORDER, WS_HSCROLL, WS_VSCROLL};

/// 縦の棒の幅 (SM_CXVSCROLL)。
pub const SM_CXVSCROLL: i32 = 17;

/// 矢印の場所の高さと、一番短いつまみ (SM_CYVSCROLL・SM_CYVTHUMB)。
pub const ARROW: u32 = 17;
/// 上下の矢印の高さの和。
const ARROWS: u32 = 34;
const _: () = assert!(ARROWS == 2 * ARROW, "矢印は二つ");
/// つまみの左端。
const THUMB_LEFT: i64 = 8;
/// 棒の地の色。
pub const TRACK: Rgb = gray(0xF0);
/// つまみの色。
const THUMB: Rgb = gray(0x85);
/// つまみの両端の行の、左の列と右の列の色。
const TIPS: [Rgb; 2] = [gray(0x92), gray(0x93)];

/// 明るさ `level` の灰色。
///
/// # 契約
/// - 後: 三つの色とも `level` @kani(user_bar_thumb)
#[flux_rs::spec(fn(u8) -> Rgb)]
const fn gray(level: u8) -> Rgb {
    Rgb { red: level, green: level, blue: level }
}

/// 上を向いた灰色の矢印の、行ごとの明るさ。左向きは縦横を入れ替えたもので、下向きと右向きはその裏返し。
const FADED_ARROW: [[u8; 10]; 6] = [
    [0xF0, 0xF0, 0xF0, 0xE2, 0xAB, 0xAB, 0xE2, 0xF0, 0xF0, 0xF0],
    [0xF0, 0xF0, 0xED, 0xAF, 0xA4, 0xA4, 0xAF, 0xED, 0xF0, 0xF0],
    [0xF0, 0xF0, 0xC4, 0xA4, 0xA4, 0xA4, 0xA4, 0xC4, 0xF0, 0xF0],
    [0xF0, 0xDA, 0xA4, 0xA4, 0xA4, 0xA4, 0xA4, 0xA4, 0xDA, 0xF0],
    [0xEF, 0xAC, 0xA4, 0xA4, 0xA4, 0xA4, 0xA4, 0xA4, 0xAC, 0xEF],
    [0xEF, 0xAF, 0xA4, 0xA4, 0xA4, 0xA4, 0xA4, 0xA4, 0xAF, 0xEF],
];
/// 灰色の矢印の先から根元までの長さの、一つ手前。
const ARROW_LAST: i64 = 5;
/// 棒の幅の向きの、灰色の矢印の始まり。
const ARROW_ACROSS: i64 = 4;
/// 上・下・右の矢印の、矢印の場所の中の始まり。左だけは一つ手前 ([`LEFT_ARROW_ALONG`])。
const ARROW_ALONG: i64 = 6;
/// 左の矢印の、矢印の場所の中の始まり。
const LEFT_ARROW_ALONG: i64 = 5;

/// 位置が頭にある棒の範囲 (最小は 0)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 最大 (nMax)。
    pub max: u32,
    /// ページ (nPage)。
    pub page: u32,
}

/// 高さ `height` の棒の、範囲 `range` のつまみの長さ。
///
/// # 契約
/// - 拒む: 矢印の間につまみの入らない高さと、動かせない範囲は `None`
/// - 後: 矢印の間の長さ × ページ / (最大 + 1) の四捨五入で、17 以上、矢印の間の長さ以下 @kani(user_bar_thumb)
#[must_use]
#[flux_rs::spec(fn(u32, Extent) -> Option<u32>)]
const fn thumb(height: u32, range: Extent) -> Option<u32> {
    let Some(track) = height.checked_sub(ARROWS) else { return None };
    let Some(length) = range.max.checked_add(1) else { return None };
    if track < ARROW || range.page >= length {
        return None;
    }
    let Some(share) = track.checked_mul(range.page) else { return None };
    let Some(rounded) = share.checked_add(length.wrapping_div(2)) else { return None };
    let Some(found) = rounded.checked_div(length) else { return None };
    Some(if found < ARROW { ARROW } else { found })
}

/// 棒の塗り一つ: 矩形と色。
pub type Fill = (Area, Rgb);

/// 内側の矩形 `inside` の右端に置く、範囲 `range` の棒の塗り。`window` はウィンドウの色。
///
/// # 契約
/// - 拒む: [`thumb`] の拒むもの、高さが 32 ビットの符号なしに収まらないものは `None`
/// - 後: 棒の地の縁の列と地、つまみ、つまみの両端の行の四つの点の順 @test(the_thumb_stays_between_the_arrows) @test(sake::guests japan::wizrich::the_japanese_host_matches_windows)
#[must_use]
pub fn track_fills(inside: Area, range: Extent, window: Rgb) -> Option<Vec<Fill>> {
    let track = Area { left: inside.right.saturating_sub(i64::from(SM_CXVSCROLL)), ..inside };
    let length = thumb(u32::try_from(track.bottom.saturating_sub(track.top)).ok()?, range)?;
    let mut fills = vec![(Area { right: track.left.saturating_add(1), ..track }, window), (Area { left: track.left.saturating_add(1), ..track }, TRACK)];
    let (left, top) = (track.left.saturating_add(THUMB_LEFT), track.top.saturating_add(i64::from(ARROW)));
    let last = top.saturating_add(i64::from(length)).saturating_sub(1);
    fills.push((Area { left, top, right: left.saturating_add(2), bottom: last.saturating_add(1) }, THUMB));
    for row in [top, last] {
        for (at, tip) in [left, left.saturating_add(1)].into_iter().zip(TIPS) {
            fills.push((Area::at(Point { x: at, y: row }, Size { width: 1, height: 1 }), tip));
        }
    }
    Some(fills)
}

/// 矢印の間の空き `room` で、0 から `max` の中の位置 `pos` のつまみが頭から下がる画素数 (四捨五入)。
///
/// # 契約
/// - 拒む: `pos` が `max` を超えるものと、積の溢れは `None`
/// - 後: `pos` が 0 なら 0、`max` なら `room`、間は `room` × `pos` / `max` の四捨五入 @test(the_thumb_slides_in_proportion) @test(sake::guests paneshown::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Slide) -> Option<u32>)]
const fn slid(slide: Slide) -> Option<u32> {
    let Slide { room, pos, max } = slide;
    if pos == 0 {
        return Some(0);
    }
    if pos > max {
        return None;
    }
    let Some(share) = room.checked_mul(pos) else { return None };
    let Some(rounded) = share.checked_add(max.wrapping_div(2)) else { return None };
    rounded.checked_div(max)
}

/// つまみの下がる量を決める値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slide {
    /// 矢印とつまみを除いた空き。
    room: u32,
    /// 位置。
    pos: u32,
    /// 最大。
    max: u32,
}

/// 内側の矩形 `inside` の右端に置く、位置 `pos` につまみがある棒の塗り ([`track_fills`] のつまみを下げたもの)。
///
/// # 契約
/// - 拒む: [`track_fills`] の拒むものと、頭でない位置でページが 0 でないもの (測っていない) と、最大を超える位置は `None`
/// - 後: 位置が 0 なら [`track_fills`] と同じ。他はつまみと両端の点を [`slid`] の画素数だけ下げる @test(the_resting_thumb_touches_an_arrow) @test(sake::guests childframe::the_default_host_matches_windows) @test(sake::guests paneshown::the_default_host_matches_windows)
#[must_use]
pub fn placed_fills(inside: Area, range: Extent, pos: u32, window: Rgb) -> Option<Vec<Fill>> {
    let mut fills = track_fills(inside, range, window)?;
    if pos != 0 {
        if range.page != 0 {
            return None;
        }
        let height = u32::try_from(inside.bottom.saturating_sub(inside.top)).ok()?;
        let room = height.checked_sub(ARROWS)?.checked_sub(thumb(height, range)?)?;
        let down = i64::from(slid(Slide { room, pos, max: range.max })?);
        for (area, _) in fills.iter_mut().skip(2) {
            area.top = area.top.saturating_add(down);
            area.bottom = area.bottom.saturating_add(down);
        }
    }
    Some(fills)
}

/// 内側の矩形 `inside` の下端に置く、範囲 `range` の横の棒の塗り。`window` はウィンドウの色。地の一番上の行はウィンドウの色 (Windows 実機 guest/childframe.golden)。
///
/// # 契約
/// - 拒む: [`thumb`] の拒むもの、幅が 32 ビットの符号なしに収まらないものは `None`
/// - 後: 棒の地と一番上の行、つまみ、つまみの両端の列の順 @test(the_lying_thumb_stays_between_the_arrows) @test(sake::guests childframe::the_default_host_matches_windows)
#[must_use]
pub fn lying_fills(inside: Area, range: Extent, window: Rgb) -> Option<Vec<Fill>> {
    let track = Area { top: inside.bottom.saturating_sub(i64::from(SM_CXVSCROLL)), ..inside };
    let length = thumb(u32::try_from(track.right.saturating_sub(track.left)).ok()?, range)?;
    let white = Area { bottom: track.top.saturating_add(1), ..track };
    let mut fills = vec![(track, TRACK), (white, window)];
    let (left, top) = (track.left.saturating_add(i64::from(ARROW)), track.top.saturating_add(THUMB_LEFT));
    let last = left.saturating_add(i64::from(length)).saturating_sub(1);
    fills.push((Area { left, top, right: last.saturating_add(1), bottom: top.saturating_add(2) }, THUMB));
    for (column, tip) in [left, last].into_iter().zip(TIPS) {
        fills.push((Area { left: column, top, right: column.saturating_add(1), bottom: top.saturating_add(2) }, tip));
    }
    Some(fills)
}

/// 縁と横の棒の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inks {
    /// 縁の色 (COLOR_WINDOWFRAME)。
    pub frame: Rgb,
    /// ウィンドウの色 (COLOR_WINDOW)。
    pub window: Rgb,
}

/// WS_BORDER を持つ子の、ウィンドウの矩形 `whole` の非クライアントの塗り: 1 画素の縁と、横の範囲 `range` があれば縁の内側の下の横の
/// 棒 ([`lying_fills`])。
///
/// # 契約
/// - 拒む: [`lying_fills`] の拒むものは `None`
/// - 後: 上下左右の縁と、横の棒の並び @test(the_border_and_the_lying_bar_stay_inside) @test(sake::guests childframe::the_default_host_matches_windows)
#[must_use]
pub fn bordered_fills(whole: Area, range: Option<Extent>, inks: Inks) -> Option<Vec<Fill>> {
    let inside = Area { left: whole.left.saturating_add(1), top: whole.top.saturating_add(1), right: whole.right.saturating_sub(1), bottom: whole.bottom.saturating_sub(1) };
    let mut fills = vec![
        (Area { bottom: inside.top, ..whole }, inks.frame),
        (Area { top: inside.bottom, ..whole }, inks.frame),
        (Area { right: inside.left, ..whole }, inks.frame),
        (Area { left: inside.right, ..whole }, inks.frame),
    ];
    if let Some(range) = range {
        fills.extend(lying_fills(inside, range, inks.window)?);
    }
    Some(fills)
}

/// 子の様式 `style` と棒の覚え `memory` の、ウィンドウの矩形 `whole` の非クライアントの塗り: 縁だけ、縁と横の棒、縦の棒だけの三つの形。
///
/// # 契約
/// - 拒む: ほかの様式、棒の範囲を置いていないか最小が 0 でないもの、横の棒の位置が 0 でないもの、縦の棒の位置が負のもの、[`bordered_fills`] と [`placed_fills`] の拒むものは `None`
/// - 後: 縁だけと縁と横の棒は [`bordered_fills`]、縦の棒は [`placed_fills`] @test(the_child_frame_follows_the_style) @test(sake::guests childframe::the_default_host_matches_windows)
#[must_use]
pub fn child_fills(style: u32, memory: Memory, whole: Area, inks: Inks) -> Option<Vec<Fill>> {
    let ranges = match memory {
        Memory::Held(ranges) => Some(ranges),
        Memory::Absent | Memory::Erased => None,
    };
    let extent = |range: Range| match range {
        Range { min: 0, max, page, .. } => u32::try_from(max).ok().map(|max| Extent { max, page }),
        Range { .. } => None,
    };
    match (style & WS_BORDER != 0, style & WS_HSCROLL != 0, style & WS_VSCROLL != 0) {
        (true, false, false) => bordered_fills(whole, None, inks),
        (true, true, false) => {
            let across = ranges?.horizontal;
            if across.pos != 0 {
                return None;
            }
            bordered_fills(whole, Some(extent(across)?), inks)
        }
        (false, false, true) => {
            let down = ranges?.vertical;
            placed_fills(whole, extent(down)?, u32::try_from(down.pos).ok()?, inks.window)
        }
        _ => None,
    }
}

/// クライアントの矩形 `client` の右と下の、動かせない縦と横の棒の塗り。`window` はウィンドウの色。
///
/// # 契約
/// - 後: 棒の地と、四つの灰色の矢印の並び @test(the_faded_bars_stay_outside_the_client) @test(sake::guests japan::wizmemo::the_japanese_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Area, Rgb) -> Vec<Fill>)]
pub fn faded_fills(client: Area, window: Rgb) -> Vec<Fill> {
    let end = |from: i64| from.saturating_add(i64::from(SM_CXVSCROLL));
    let track = Area { left: client.right, top: client.top, right: end(client.right), bottom: end(client.bottom) };
    let mut fills = vec![
        (track, TRACK),
        (Area { left: client.left, top: client.bottom, ..track }, TRACK),
        (Area { left: client.right, top: client.top, right: client.right.saturating_add(1), bottom: client.bottom }, window),
        (Area { left: client.left, top: client.bottom, right: client.right, bottom: client.bottom.saturating_add(1) }, window),
    ];
    let place = i64::from(ARROW);
    let (across, down) = (client.right.saturating_add(ARROW_ACROSS), client.bottom.saturating_add(ARROW_ACROSS));
    let (up, left) = (client.top.saturating_add(ARROW_ALONG), client.left.saturating_add(LEFT_ARROW_ALONG));
    let below = client.bottom.saturating_sub(place).saturating_add(ARROW_ALONG);
    let right = client.right.saturating_sub(place).saturating_add(ARROW_ALONG);
    for (row, levels) in (0i64..).zip(FADED_ARROW) {
        let mut at = 0i64;
        let mut rest = levels.as_slice();
        while let Some(&level) = rest.first() {
            let mut length = 0i64;
            while rest.first() == Some(&level) {
                rest = rest.get(1..).absent(Absent::PastEnd, &[]);
                length = length.saturating_add(1);
            }
            let color = gray(level);
            let back = ARROW_LAST.saturating_sub(row);
            if color != TRACK {
                let (x, y) = (across.saturating_add(at), down.saturating_add(at));
                fills.extend([
                    (Area::at(Point { x, y: up.saturating_add(row) }, Size { width: length, height: 1 }), color),
                    (Area::at(Point { x, y: below.saturating_add(back) }, Size { width: length, height: 1 }), color),
                    (Area::at(Point { x: left.saturating_add(row), y }, Size { width: 1, height: length }), color),
                    (Area::at(Point { x: right.saturating_add(back), y }, Size { width: 1, height: length }), color),
                ]);
            }
            at = at.saturating_add(length);
        }
    }
    fills
}

