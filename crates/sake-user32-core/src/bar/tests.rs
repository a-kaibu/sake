//! 棒の絵の形の、任意の大きさと範囲で成り立つ性質の試験。

use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};
use sake_raster::color::Rgb;
use sake_raster::gdi::region::Area;

use super::{ARROW, Extent, SM_CXVSCROLL, TRACK, faded_fills, thumb, track_fills, Inks, bordered_fills, lying_fills};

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
        let Some(fills) = bordered_fills(whole, Extent { max, page: 0 }, Inks { frame, window: WINDOW }) else { return Ok(()) };
        prop_assert!(fills.iter().all(|&(area, _)| within(area, whole)), "{fills:?}");
        prop_assert!(fills.iter().take(4).all(|&(_, color)| color == frame));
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
}
