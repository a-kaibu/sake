//! 縁の中に棒を持つ子の非クライアントの塗り。

use sake_raster::gdi::region::Area;

use super::{ARROW, ARROWS, Extent, Fill, Inks, SM_CXVSCROLL, TRACK, bordered_fills, lying_fills, placed_fills};
use crate::scroll::{Memory, Range, Ranges};
use crate::styles::{WS_BORDER, WS_HSCROLL, WS_VSCROLL};

/// 縁の中に縦の棒 (`down` は範囲と位置) と、`across` があれば横の棒を持つ子の、ウィンドウの矩形 `whole` の非クライアントの塗り。二つの棒が
/// あれば、縦は下の、横は右の棒の幅だけ短く、右下の角は地の色。つまみの入らない縦の棒は地だけ (Windows 実機 guest/paneadd.golden)。
///
/// # 契約
/// - 拒む: [`lying_fills`] と [`placed_fills`] の拒むもの (つまみの入らない高さは除く) は `None`
/// - 後: 四辺の縁、横の棒と角、縦の棒の順 @test(the_cornered_bars_do_not_overlap) @test(sake::guests paneadd::the_default_host_matches_windows)
#[must_use]
fn cornered_fills(whole: Area, across: Option<Extent>, (range, pos): (Extent, u32), inks: Inks) -> Option<Vec<Fill>> {
    let mut fills = bordered_fills(whole, None, inks)?;
    let mut inside = Area { left: whole.left.saturating_add(1), top: whole.top.saturating_add(1), right: whole.right.saturating_sub(1), bottom: whole.bottom.saturating_sub(1) };
    if let Some(across) = across {
        let (left, top) = (inside.right.saturating_sub(i64::from(SM_CXVSCROLL)), inside.bottom.saturating_sub(i64::from(SM_CXVSCROLL)));
        fills.extend(lying_fills(Area { right: left, ..inside }, across, inks.window)?);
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
        (true, false, true) => {
            let down = ranges?.vertical;
            cornered_fills(whole, None, (extent(down)?, u32::try_from(down.pos).ok()?), inks)
        }
        (true, true, true) => {
            let Ranges { horizontal: across, vertical: down } = ranges?;
            if across.pos != 0 {
                return None;
            }
            cornered_fills(whole, Some(extent(across)?), (extent(down)?, u32::try_from(down.pos).ok()?), inks)
        }
        _ => None,
    }
}
