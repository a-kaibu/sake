//! 縁の中に棒を持つ子の非クライアントの塗り。

use sake_raster::gdi::region::Area;

use super::{ARROW, ARROWS, Extent, Fill, Inks, SM_CXVSCROLL, TRACK, bordered_fills, lying_placed, placed_fills, within_border};
use crate::scroll::{Memory, Range, Ranges};
use crate::styles::{WS_BORDER, WS_HSCROLL, WS_VSCROLL};

/// 縁の中に縦の棒 (`down` は範囲と位置) と、`across` があれば横の棒 (範囲と位置)を持つ子の、ウィンドウの矩形 `whole` の非クライアントの塗り。
///
/// # 契約
/// - 拒む: [`inner_bars`] の拒むものは `None`
/// - 後: 四辺の縁、[`inner_bars`] の順 @test(the_cornered_bars_do_not_overlap) @test(sake::guests paneadd::the_default_host_matches_windows)
#[must_use]
fn cornered_fills(whole: Area, across: Option<(Extent, u32)>, down: (Extent, u32), inks: Inks) -> Option<Vec<Fill>> {
    let mut fills = bordered_fills(whole, None, inks)?;
    fills.extend(inner_bars(within_border(whole), across, down, inks)?);
    Some(fills)
}

/// 矩形 `inside` の右の縦の棒と、`across` があれば下の横の棒の塗り。二つの棒があれば、縦は下の、横は右の棒の幅だけ短く、右下の角は地の色。
/// つまみの入らない縦の棒は地だけ (Windows 実機 guest/paneadd.golden と guest/listscroll.golden)。
///
/// # 契約
/// - 拒む: [`lying_placed`] と [`placed_fills`] の拒むもの (つまみの入らない高さは除く) は `None`
/// - 後: 横の棒と角、縦の棒の順 @test(the_cornered_bars_do_not_overlap) @test(sake::guests listscroll::the_default_host_matches_windows)
fn inner_bars(mut inside: Area, across: Option<(Extent, u32)>, (range, pos): (Extent, u32), inks: Inks) -> Option<Vec<Fill>> {
    let mut fills = Vec::new();
    if let Some((across, at)) = across {
        let (left, top) = (inside.right.saturating_sub(i64::from(SM_CXVSCROLL)), inside.bottom.saturating_sub(i64::from(SM_CXVSCROLL)));
        fills.extend(lying_placed(Area { right: left, ..inside }, across, at, inks.window)?);
        fills.push((Area { left, top, ..inside }, TRACK));
        inside.bottom = top;
    }
    let height = u32::try_from(inside.bottom.saturating_sub(inside.top)).ok()?;
    if height.checked_sub(ARROWS).is_some_and(|room| room < ARROW) {
        let left = inside.right.saturating_sub(i64::from(SM_CXVSCROLL));
        fills.push((Area { left, right: left.saturating_add(1), ..inside }, inks.window));
        fills.push((Area { left: left.saturating_add(1), ..inside }, TRACK));
    } else {
        fills.extend(placed_fills(inside, range, pos, inks.window)?);
    }
    Some(fills)
}

/// WS_EX_CLIENTEDGE の縁の内側 `inside` の、様式 `style` と棒の覚え `memory` の棒の塗り (Windows 実機 guest/listedge.golden)。
///
/// # 契約
/// - 拒む: 棒の範囲を置いていないか、棒の位置が負のもの、最大が負のもの、[`lying_placed`] と [`inner_bars`] の拒むものは `None`
/// - 後: 横の棒だけなら下、縦の棒があれば [`inner_bars`] の順 @test(edged_bars_stay_inside) @test(sake::guests listedge::the_default_host_matches_windows)
#[must_use]
pub fn edged_fills(style: u32, memory: Memory, inside: Area, inks: Inks) -> Option<Vec<Fill>> {
    let Memory::Held(ranges) = memory else { return None };
    let bar = |range: Range| Some((Extent { max: u32::try_from(range.max).ok()?, page: range.page }, u32::try_from(range.pos).ok()?));
    let across = if style & WS_HSCROLL != 0 { Some(bar(ranges.horizontal)?) } else { None };
    if style & WS_VSCROLL != 0 {
        return inner_bars(inside, across, bar(ranges.vertical)?, inks);
    }
    match across {
        Some((extent, pos)) => lying_placed(inside, extent, pos, inks.window),
        None => Some(Vec::new()),
    }
}

/// 子の様式 `style` と棒の覚え `memory` の、ウィンドウの矩形 `whole` の非クライアントの塗り: 縁だけ、縁と横の棒、縦の棒だけ、両方の棒と、縁のある縦の棒の形。
///
/// # 契約
/// - 拒む: ほかの様式、棒の範囲を置いていないか最小が 0 でないもの、棒の位置が負のもの、[`bordered_fills`] と [`placed_fills`] の拒むものは `None`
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
            bordered_fills(whole, Some((extent(across)?, u32::try_from(across.pos).ok()?)), inks)
        }
        (false, false, true) => {
            let down = ranges?.vertical;
            placed_fills(whole, extent(down)?, u32::try_from(down.pos).ok()?, inks.window)
        }
        (true, false, true) => {
            let down = ranges?.vertical;
            cornered_fills(whole, None, (extent(down)?, u32::try_from(down.pos).ok()?), inks)
        }
        (true, true, true) => {
            let Ranges { horizontal: across, vertical: down } = ranges?;
            cornered_fills(whole, Some((extent(across)?, u32::try_from(across.pos).ok()?)), (extent(down)?, u32::try_from(down.pos).ok()?), inks)
        }
        (false, true, true) => {
            let Ranges { horizontal: across, vertical: down } = ranges?;
            inner_bars(whole, Some((extent(across)?, u32::try_from(across.pos).ok()?)), (extent(down)?, u32::try_from(down.pos).ok()?), inks)
        }
        _ => None,
    }
}
