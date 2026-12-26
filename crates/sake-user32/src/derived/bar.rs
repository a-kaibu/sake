//! 受け継いだ欄の非クライアントの絵: 沈んだ縁と、スクロールの棒。
//!
//! 808 (Windows 11 の視覚の様式。guest/wizrich.ja-golden の picture viewer と guest/wizlines.ja-golden の picture narrow):
//! - 縁は外が COLOR_3DSHADOW と COLOR_3DHILIGHT、内が COLOR_3DDKSHADOW と COLOR_3DLIGHT。
//! - 棒は幅 17 で、左端の 1 列が COLOR_WINDOW、残りの 16 列が F0F0F0。上下の 17 行は矢印の場所で、指していない間は何も描かない。
//! - つまみは左端の列を 0 と数えて 8 と 9 の 2 列だけで、色は 858585、両端の行だけ 929292 と 939393。長さは、矢印の間の長さ × ページ / (最大 + 1) を
//!   四捨五入したもので、17 より短くならない。
//!
//! 複数行の入力欄の、動かせない縦と横の棒 (guest/wizmemo.ja-golden の picture memo) は、つまみが無く、端の矢印が灰色で現れる。クライアントに
//! 接する一列は COLOR_WINDOW で、二つの棒の間の角は全て F0F0F0。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake_geom::{Point, Size};
use sake_gdi32::look::Op;
use sake_gdi32::surface::{Area, Rgb};
use super::super::control::SM_CXVSCROLL;
use super::super::control::look::sunken;
use super::super::syscolor::{Color, rgb};

/// 矢印の場所の高さと、一番短いつまみ (SM_CYVSCROLL・SM_CYVTHUMB)。
const ARROW: u32 = 17;
/// 上下の矢印の高さの和。
const ARROWS: u32 = 34;
const _: () = assert!(ARROWS == 2 * ARROW, "矢印は二つ");
/// つまみの左端。
const THUMB_LEFT: i64 = 8;
/// 棒の地の色。
const TRACK: Rgb = gray(0xF0);
/// つまみの色。
const THUMB: Rgb = gray(0x85);
/// つまみの両端の行の、左の列と右の列の色。
const TIPS: [Rgb; 2] = [gray(0x92), gray(0x93)];

/// 明るさ `level` の灰色。
///
/// # 契約
/// - 後: 三つの色とも `level` @kani(user_bar_thumb)
///
/// 篩型で絞らない: 明るさはどの値でも (写すだけ)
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
pub(crate) struct Extent {
    /// 最大 (nMax)。
    pub(crate) max: u32,
    /// ページ (nPage)。
    pub(crate) page: u32,
}

/// 高さ `height` の棒の、範囲 `range` のつまみの長さ。
///
/// # 契約
/// - 拒む: 矢印の間につまみの入らない高さと、動かせない範囲は `None`
/// - 後: 矢印の間の長さ × ページ / (最大 + 1) の四捨五入で、17 以上、矢印の間の長さ以下 @kani(user_bar_thumb)
///
/// 篩型で絞らない: 高さと範囲はどの値でも (桁あふれは断る)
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

/// 沈んだ縁の矩形 `whole` と、棒 `bar` があれば右の内側の棒の絵。
///
/// # 契約
/// - 拒む: [`thumb`] の拒むものは `None`
/// - 後: 縁の並びと、棒の地とつまみの並び @test(sake::wizard wizrich_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(Area, Option<Extent>) -> Option<Vec<Op>>)]
pub(super) fn frame(whole: Area, bar: Option<Extent>) -> Option<Vec<Op>> {
    let mut ops = Vec::new();
    let inside = sunken(&mut ops, whole);
    let Some(range) = bar else { return Some(ops) };
    let track = Area { left: inside.right.saturating_sub(i64::from(SM_CXVSCROLL)), ..inside };
    let length = thumb(u32::try_from(track.bottom.saturating_sub(track.top)).ok()?, range)?;
    ops.push(Op::Fill(Area { right: track.left.saturating_add(1), ..track }, rgb(Color::Window)));
    ops.push(Op::Fill(Area { left: track.left.saturating_add(1), ..track }, TRACK));
    let (left, top) = (track.left.saturating_add(THUMB_LEFT), track.top.saturating_add(i64::from(ARROW)));
    let last = top.saturating_add(i64::from(length)).saturating_sub(1);
    ops.push(Op::Fill(Area { left, top, right: left.saturating_add(2), bottom: last.saturating_add(1) }, THUMB));
    for row in [top, last] {
        for (at, tip) in [left, left.saturating_add(1)].into_iter().zip(TIPS) {
            ops.push(Op::Fill(Area::at(Point { x: at, y: row }, Size { width: 1, height: 1 }), tip));
        }
    }
    Some(ops)
}

/// クライアントの矩形 `client` の右と下の、動かせない縦と横の棒の絵。
///
/// # 契約
/// - 後: 棒の地と、四つの灰色の矢印の並び @test(sake::wizard wizmemo_matches_japanese_windows)
///
/// 篩型で絞らない: 座標はどの値でも (飽和する)
#[flux_rs::spec(fn(Area) -> Vec<Op>)]
pub(super) fn faded(client: Area) -> Vec<Op> {
    let end = |from: i64| from.saturating_add(i64::from(SM_CXVSCROLL));
    let track = Area { left: client.right, top: client.top, right: end(client.right), bottom: end(client.bottom) };
    let mut ops = vec![
        Op::Fill(track, TRACK),
        Op::Fill(Area { left: client.left, top: client.bottom, ..track }, TRACK),
        Op::Fill(Area { left: client.right, top: client.top, right: client.right.saturating_add(1), bottom: client.bottom }, rgb(Color::Window)),
        Op::Fill(Area { left: client.left, top: client.bottom, right: client.right, bottom: client.bottom.saturating_add(1) }, rgb(Color::Window)),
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
                ops.extend([
                    Op::Fill(Area::at(Point { x, y: up.saturating_add(row) }, Size { width: length, height: 1 }), color),
                    Op::Fill(Area::at(Point { x, y: below.saturating_add(back) }, Size { width: length, height: 1 }), color),
                    Op::Fill(Area::at(Point { x: left.saturating_add(row), y }, Size { width: 1, height: length }), color),
                    Op::Fill(Area::at(Point { x: right.saturating_add(back), y }, Size { width: 1, height: length }), color),
                ]);
            }
            at = at.saturating_add(length);
        }
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::{Extent, thumb};

    /// 測ったつまみの長さ (guest/wizrich.ja-golden と guest/wizlines.ja-golden)。
    #[test]
    fn the_measured_thumbs() {
        assert_eq!(thumb(185, Extent { max: 236, page: 184 }), Some(117));
        assert_eq!(thumb(96, Extent { max: 108, page: 95 }), Some(54));
        assert_eq!(thumb(96, Extent { max: 480, page: 95 }), Some(17));
        assert_eq!(thumb(50, Extent { max: 480, page: 49 }), None);
        assert_eq!(thumb(96, Extent { max: 95, page: 96 }), None);
    }
}
