//! 棒の絵の形の、任意の大きさと範囲で成り立つ性質の試験。

use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};
use sake_raster::color::Rgb;
use sake_raster::gdi::region::Area;

use crate::scroll::{Memory, Range, Ranges, Side};
use crate::styles::{WS_BORDER, WS_HSCROLL, WS_VSCROLL};
use super::{child_fills, ARROW,  Extent, SM_CXVSCROLL, TRACK, faded_fills, placed_fills, thumb, track_fills, Inks, bordered_fills, lying_fills, lying_placed};

const WINDOW: Rgb = Rgb { red: 1, green: 2, blue: 3 };

#[test]
fn the_measured_thumbs() {
    assert_eq!(thumb(185, Extent { max: 236, page: 184 }), Some(117));
    assert_eq!(thumb(96, Extent { max: 108, page: 95 }), Some(54));
    assert_eq!(thumb(96, Extent { max: 480, page: 95 }), Some(17));
    assert_eq!(thumb(50, Extent { max: 480, page: 49 }), None);
    assert_eq!(thumb(96, Extent { max: 95, page: 96 }), None);
}

fn within(area: Area, outer: Area) -> bool {
    area.left >= outer.left && area.right <= outer.right && area.top >= outer.top && area.bottom <= outer.bottom
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 棒の塗りは内側の右端の幅の中に収まり、つまみは上下の矢印の間にある。
    #[test]
    fn the_thumb_stays_between_the_arrows(left in -500i64..500, top in -500i64..500, width in 17i64..400, height in 0i64..600, max in 0u32..2000, page in 0u32..2000) {
        let inside = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let fills = track_fills(inside, Extent { max, page }, WINDOW);
        let length = thumb(u32::try_from(height).unwrap_or(0), Extent { max, page });
        prop_assert_eq!(fills.is_some(), length.is_some());
        let Some(fills) = fills else { return Ok(()) };
        let track = Area { left: inside.right.saturating_sub(i64::from(SM_CXVSCROLL)), ..inside };
        prop_assert!(fills.iter().all(|&(area, _)| within(area, track)), "{fills:?}");
        let between = Area { top: track.top.saturating_add(i64::from(ARROW)), bottom: track.bottom.saturating_sub(i64::from(ARROW)), ..track };
        prop_assert!(fills.iter().skip(2).all(|&(area, _)| within(area, between)), "{fills:?}");
        prop_assert_eq!(fills.first().map(|&(_, color)| color), Some(WINDOW));
    }

    /// 横の棒の塗りは内側の下端の高さの中に収まり、つまみは左右の矢印の間にある。
    #[test]
    fn the_lying_thumb_stays_between_the_arrows(left in -500i64..500, top in -500i64..500, width in 0i64..600, height in 17i64..400, max in 0u32..2000, page in 0u32..2000) {
        let inside = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let fills = lying_fills(inside, Extent { max, page }, WINDOW);
        let length = thumb(u32::try_from(width).unwrap_or(0), Extent { max, page });
        prop_assert_eq!(fills.is_some(), length.is_some());
        let Some(fills) = fills else { return Ok(()) };
        let track = Area { top: inside.bottom.saturating_sub(i64::from(SM_CXVSCROLL)), ..inside };
        prop_assert!(fills.iter().all(|&(area, _)| within(area, track)), "{fills:?}");
        let between = Area { left: track.left.saturating_add(i64::from(ARROW)), right: track.right.saturating_sub(i64::from(ARROW)), ..track };
        prop_assert!(fills.iter().skip(2).all(|&(area, _)| within(area, between)), "{fills:?}");
    }

    /// 縁と横の棒の塗りはウィンドウの矩形の中に収まり、初めの四つは縁の色。
    #[test]
    fn the_border_and_the_lying_bar_stay_inside(left in -500i64..500, top in -500i64..500, width in 60i64..400, height in 20i64..400, max in 40u32..2000) {
        let whole = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let frame = Rgb { red: 3, green: 2, blue: 1 };
        let Some(fills) = bordered_fills(whole, (max % 2 == 0).then_some((Extent { max, page: 0 }, max / 2)), Inks { frame, window: WINDOW }) else { return Ok(()) };
        prop_assert!(fills.iter().all(|&(area, _)| within(area, whole)), "{fills:?}");
        prop_assert!(fills.iter().take(4).all(|&(_, color)| color == frame));
    }

    /// 端に止まるつまみは、その側の矢印に着き、矢印の間にある。
    #[test]
    fn the_resting_thumb_touches_an_arrow(top in -500i64..500, height in 0i64..600, max in 0u32..2000, page in 0u32..2000) {
        let inside = Area { left: 0, top, right: 40, bottom: top.saturating_add(height) };
        let at = |pos| placed_fills(inside, Extent { max, page }, pos, WINDOW);
        let (Some(high), Some(low)) = (at(0), at(max.saturating_sub(page.saturating_sub(1)))) else { return Ok(()) };
        let edge = |fills: &[super::Fill]| fills.get(2).map(|&(area, _)| (area.top, area.bottom));
        prop_assert_eq!(edge(&high).map(|(found, _)| found), Some(top.saturating_add(i64::from(ARROW))));
        prop_assert_eq!(edge(&low).map(|(_, found)| found), Some(inside.bottom.saturating_sub(i64::from(ARROW))));
    }

    /// ページがあるつまみは、最大からページの分を引いた位置で下の矢印に着き、それより先の位置は置けない。
    #[test]
    fn the_thumb_slides_over_the_reachable_positions(height in 0u32..600, max in 1u32..2000, page in 2u32..2000) {
        let inside = Area { left: 0, top: 0, right: 40, bottom: i64::from(height) };
        let reach = max.saturating_sub(page.saturating_sub(1));
        let at = |pos| placed_fills(inside, Extent { max, page }, pos, WINDOW);
        let Some(low) = at(reach) else { return Ok(()) };
        if reach > 0 {
            prop_assert_eq!(low.get(2).map(|&(area, _)| area.bottom), Some(inside.bottom.saturating_sub(i64::from(ARROW))));
        }
        prop_assert!(at(reach.saturating_add(1)).is_none());
    }

    /// 位置が進むとつまみは下がり続け、最大で下の矢印に着く。
    #[test]
    fn the_thumb_slides_in_proportion(height in 51u32..600, max in 1u32..2000, a in 0u32..2000, b in 0u32..2000) {
        let inside = Area { left: 0, top: 0, right: 40, bottom: i64::from(height) };
        let (low, high) = (a.min(b).min(max), a.max(b).min(max));
        let top = |pos| placed_fills(inside, Extent { max, page: 0 }, pos, WINDOW).and_then(|fills| fills.get(2).map(|&(area, _)| area.top));
        prop_assert!(top(low) <= top(high));
        prop_assert!(top(max.saturating_add(1)).is_none());
    }

    /// 横のつまみは位置が増えるほど右へ下がり、最大を超える位置は無い。
    #[test]
    fn the_lying_thumb_slides_in_proportion(width in 51u32..600, max in 1u32..2000, a in 0u32..2000, b in 0u32..2000) {
        let inside = Area { left: 0, top: 0, right: i64::from(width), bottom: 40 };
        let (low, high) = (a.min(b).min(max), a.max(b).min(max));
        let left = |pos| lying_placed(inside, Extent { max, page: 0 }, pos, WINDOW).and_then(|fills| fills.get(2).map(|&(area, _)| area.left));
        prop_assert!(left(low) <= left(high));
        prop_assert!(left(max.saturating_add(1)).is_none());
    }

    /// 子の枠は、測った様式の形だけを描き、ほかは描かない。
    #[test]
    fn the_child_frame_follows_the_style(bordered in any::<bool>(), across in any::<bool>(), down in any::<bool>(), held in any::<bool>(), pos in 0i32..3, max in 2i32..3) {
        let style = [(bordered, WS_BORDER), (across, WS_HSCROLL), (down, WS_VSCROLL)].into_iter().filter(|&(set, _)| set).fold(0, |all, (_, bit)| all | bit);
        let range = Range { min: 0, max, page: 0, pos };
        let memory = if held { Memory::Held(Ranges::DEFAULT.with(Side::Horizontal, range).with(Side::Vertical, range)) } else { Memory::Absent };
        let whole = Area { left: 0, top: 0, right: 100, bottom: 100 };
        let fills = child_fills(style, memory, whole, Inks { frame: WINDOW, window: WINDOW });
        let drawn = match (bordered, across, down) {
            (true, false, false) => true,
            (true, true, _) | (_, false, true) | (false, true, true) => held && pos <= max,
            (false, _, false) => false,
        };
        prop_assert_eq!(fills.is_some(), drawn);
    }

    /// 動かせない棒の塗りは、クライアントの右と下の棒の場所にだけあり、地の色で始まる。
    #[test]
    fn the_faded_bars_stay_outside_the_client(left in -500i64..500, top in -500i64..500, width in 40i64..400, height in 40i64..400, dx in any::<u8>()) {
        let client = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let fills = faded_fills(client, WINDOW);
        let bar = i64::from(SM_CXVSCROLL);
        let whole = Area { right: client.right.saturating_add(bar), bottom: client.bottom.saturating_add(bar), ..client };
        for &(area, _) in &fills {
            prop_assert!(within(area, whole), "{area:?}");
            prop_assert!(area.left >= client.right || area.top >= client.bottom, "{area:?}");
        }
        prop_assert_eq!(fills.first().map(|&(_, color)| color), Some(TRACK));
        let moved = Area { left: client.left.saturating_add(i64::from(dx)), right: client.right.saturating_add(i64::from(dx)), ..client };
        let shifted: Vec<_> = fills.iter().map(|&(area, color)| (Area { left: area.left.saturating_add(i64::from(dx)), right: area.right.saturating_add(i64::from(dx)), ..area }, color)).collect();
        prop_assert_eq!(faded_fills(moved, WINDOW), shifted);
    }

    /// 二つの棒のある子の塗りは、ウィンドウの中にあり、右下の角は地の色。
    #[test]
    fn the_cornered_bars_do_not_overlap(width in 60i64..300, height in 40i64..300, max in 2i32..100) {
        let range = Range { min: 0, max, page: 0, pos: 0 };
        let memory = Memory::Held(Ranges::DEFAULT.with(Side::Horizontal, range).with(Side::Vertical, range));
        let whole = Area { left: 0, top: 0, right: width, bottom: height };
        let fills = child_fills(WS_BORDER | WS_HSCROLL | WS_VSCROLL, memory, whole, Inks { frame: WINDOW, window: WINDOW });
        if let Some(fills) = fills {
            let bar = i64::from(SM_CXVSCROLL);
            let corner = Area { left: width.saturating_sub(1).saturating_sub(bar), top: height.saturating_sub(1).saturating_sub(bar), right: width.saturating_sub(1), bottom: height.saturating_sub(1) };
            prop_assert!(fills.contains(&(corner, TRACK)));
            for &(area, _) in &fills {
                prop_assert!(within(area, whole), "{area:?}");
            }
        }
    }

    /// 縁の内側の棒の塗りは内側に収まり、棒の無い様式は何も塗らない。
    #[test]
    fn edged_bars_stay_inside(across in any::<bool>(), down in any::<bool>(), width in 100i64..400, height in 100i64..400, max in 40u32..2000) {
        let style = if across { WS_HSCROLL } else { 0 } | if down { WS_VSCROLL } else { 0 };
        let range = Range { min: 0, max: i32::try_from(max).unwrap_or(40), page: 10, pos: 0 };
        let memory = Memory::Held(Ranges::DEFAULT.with(Side::Horizontal, range).with(Side::Vertical, range));
        let inside = Area { left: 2, top: 2, right: width, bottom: height };
        let fills = super::edged_fills(style, memory, inside, Inks { frame: WINDOW, window: WINDOW });
        prop_assert!(fills.is_some());
        let Some(fills) = fills else { return Ok(()) };
        prop_assert_eq!(fills.is_empty(), !across && !down);
        prop_assert!(fills.iter().all(|&(area, _)| within(area, inside)), "{fills:?}");
    }
}
