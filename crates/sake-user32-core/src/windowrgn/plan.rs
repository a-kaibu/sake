//! SetWindowRgn で描き直す所と送るメッセージの旗を決める (Windows 実機 guest/windowrgn.golden)。
//!
//! - 描き直すのは、見えるウィンドウを描き直すと頼んだときだけ。WM_NCPAINT の領域は、古い領域と新しい領域の違う所。
//! - 更新の領域は、新しく見えるようになる所。狭めるだけなら自分へは何も送らない。最上位のウィンドウを空の領域にすると全体を描き直す。
//! - 子では、違う所を親の更新の領域にして、親をすぐに消去する。

use sake_gdi32_core::surface::{Area, Region};
use sake_geom::{Point, Size};
use sake_raster::gdi::region::{Mode, combine_scanline};

use crate::cases::User32Case;

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED と、SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE と名前の無い旗。
const FLAGS: u32 = 0x0100_1837;
/// SWP_NOREDRAW。
const NOREDRAW: u32 = 0x0008;

/// 決めるのに使うウィンドウの様子。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Before {
    /// ウィンドウの大きさ。
    pub size: Size<i64>,
    /// 今の領域 (`None` は全体)。
    pub old: Option<Region>,
    /// 新しい領域。
    pub new: Option<Region>,
    /// 描き直すと頼んだか (bRedraw)。
    pub redraw: bool,
    /// 画面に出ているか。
    pub shown: bool,
    /// 子か。
    pub child: bool,
}

/// 決めたこと。領域はウィンドウの左上を原点にする。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// WM_WINDOWPOSCHANGING の旗。
    pub asked: u32,
    /// WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の旗。
    pub placed: u32,
    /// 子の親を描き直す所。
    pub parent: Region,
    /// 自分の WM_NCPAINT の領域。空なら自分へは描き直しを送らない。
    pub frame: Region,
    /// 自分の更新の領域に足す所。
    pub update: Region,
}

/// 描き直す所を決める。
///
/// # Errors
///
/// 測っていない形: 子を空の領域にする、全体でない領域から空の領域にして描き直す。
///
/// # 契約
/// - 後: 描き直さないか見えないなら三つの領域は空。更新の領域は新しい領域の中 (空にする最上位は全体) @test(a_shrink_repaints_nothing_of_its_own) @test(an_empty_region_repaints_the_whole_window)
pub fn plan(before: &Before) -> Result<Plan, User32Case> {
    let Before { size, ref old, ref new, redraw, shown, child } = *before;
    let whole = Area::at(Point { x: 0, y: 0 }, size);
    let within = |shape: &Option<Region>| match shape {
        Some(shape) => shape.intersect(whole),
        None => Region::rect(whole),
    };
    let (old, new) = (within(old), within(new));
    if child && before.new.as_ref().is_some_and(Region::is_empty) {
        return Err(User32Case::RegionEmptyChild);
    }
    let asked = if redraw { FLAGS } else { FLAGS | NOREDRAW };
    let placed = if shown { asked } else { FLAGS | NOREDRAW };
    let none = Region::default();
    let mut plan = Plan { asked, placed, parent: none.clone(), frame: none.clone(), update: none };
    if !(redraw && shown) {
        return Ok(plan);
    }
    let changed = combine_scanline(old.areas(), new.areas(), Mode::Xor);
    let exposed = combine_scanline(new.areas(), old.areas(), Mode::Diff);
    if child {
        plan.parent = changed.clone();
    }
    if !child && new.is_empty() && !changed.is_empty() {
        if old != Region::rect(whole) {
            return Err(User32Case::RegionEmptiedPart);
        }
        plan.frame = changed;
        plan.update = Region::rect(whole);
    } else if !exposed.is_empty() {
        plan.frame = changed;
        plan.update = exposed;
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size<i64> = Size { width: 200, height: 150 };

    fn part(left: i64, top: i64, right: i64, bottom: i64) -> Region {
        Region::rect(Area { left, top, right, bottom })
    }

    fn shown(old: Option<Region>, new: Option<Region>, child: bool) -> Before {
        Before { size: SIZE, old, new, redraw: true, shown: true, child }
    }

    #[test]
    fn a_shrink_repaints_nothing_of_its_own() {
        let top = plan(&shown(None, Some(part(10, 10, 100, 80)), false)).unwrap();
        assert!(top.frame.is_empty() && top.update.is_empty() && top.parent.is_empty());
        let child = plan(&shown(None, Some(part(0, 0, 30, 20)), true)).unwrap();
        assert!(child.frame.is_empty() && child.update.is_empty() && !child.parent.is_empty());
        assert_eq!(plan(&shown(None, Some(part(0, 0, 0, 0)), true)), Err(User32Case::RegionEmptyChild));
    }

    #[test]
    fn an_empty_region_repaints_the_whole_window() {
        let emptied = plan(&shown(None, Some(Region::default()), false)).unwrap();
        assert_eq!((emptied.frame, emptied.update), (part(0, 0, 200, 150), part(0, 0, 200, 150)));
        assert_eq!(plan(&shown(Some(part(0, 0, 5, 5)), Some(Region::default()), false)), Err(User32Case::RegionEmptiedPart));
    }

    #[test]
    fn a_hidden_window_is_only_told() {
        let hidden = plan(&Before { shown: false, ..shown(None, Some(part(1, 1, 9, 9)), false) }).unwrap();
        assert_eq!((hidden.asked, hidden.placed), (FLAGS, FLAGS | NOREDRAW));
        assert!(hidden.frame.is_empty() && hidden.update.is_empty());
        let quiet = plan(&Before { redraw: false, ..shown(None, Some(part(1, 1, 9, 9)), false) }).unwrap();
        assert_eq!((quiet.asked, quiet.placed), (FLAGS | NOREDRAW, FLAGS | NOREDRAW));
    }
}
