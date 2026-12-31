//! TrackPopupMenuEx の避ける長方形のあるポップアップの置き場所。
//!
//! Windows 実機 (guest/menuex.golden) で測った規則:
//! - 先に避ける長方形を見ないで置く。右の端をはみ出せば画面の端に寄せ (左も同じ)、下が作業の領域をはみ出せば指した点の上に
//!   開く。指した点が作業の領域の下の外にあれば、作業の領域ではなく画面の下の端を使う。
//! - 置いた所が避ける長方形と重なれば、TPM_VERTICAL が無いときは横へ、あるときは縦へ動かす。左 (上) に揃えるときは長方形の
//!   右 (下) を先に試し、右 (下) に揃えるときは左 (上) を先に試す。画面に入らなければ反対の側。
//! - 空の長方形や重ならない長方形は何も変えない。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};

use super::{Across, Anchor, Down, OffScreen};

/// 画面の大きさと作業の領域の下の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// 画面の大きさ。
    pub screen: Size<i32>,
    /// 作業の領域の下の端。
    pub work_bottom: i32,
}

impl Bounds {
    /// 指した点の縦の位置 `y` のメニューが下に使える端。
    const fn floor(self, y: i32) -> i32 {
        if y > self.work_bottom { self.screen.height } else { self.work_bottom }
    }

    /// 左上 `at` の大きさ `menu` のメニューが、画面の左右と上、下の端 `floor` の内側にある。
    const fn holds(self, at: Point<i32>, menu: Size<i32>, floor: i32) -> bool {
        at.x >= 0 && at.y >= 0 && at.x.saturating_add(menu.width) <= self.screen.width && at.y.saturating_add(menu.height) <= floor
    }
}

/// 左上 `at` の大きさ `menu` のメニューが `area` と重なる。
const fn overlaps(at: Point<i32>, menu: Size<i32>, area: Rect<i32>) -> bool {
    area.left < area.right
        && area.top < area.bottom
        && at.x < area.right
        && area.left < at.x.saturating_add(menu.width)
        && at.y < area.bottom
        && area.top < at.y.saturating_add(menu.height)
}

/// 大きさ `menu` のメニューを、画面の長方形 `area` を避けて置く左上。`vertical` は TPM_VERTICAL。
///
/// # Errors
/// どちらの側にも画面に入る場所が無ければ [`OffScreen`] (寄せ方を測っていない)。
///
/// # 契約
/// - 後: 画面に入り、`area` と重ならない場所 @test(the_menu_stays_on_screen_and_out_of_the_area)
pub fn place(anchor: Anchor, menu: Size<i32>, bounds: Bounds, (area, vertical): (Rect<i32>, bool)) -> Result<Point<i32>, OffScreen> {
    let aligned = match anchor.across {
        Across::Left => anchor.at.x,
        Across::Right => anchor.at.x.saturating_sub(menu.width),
    };
    let x = aligned.min(bounds.screen.width.saturating_sub(menu.width)).max(0);
    let below = match anchor.down {
        Down::Top => anchor.at.y,
        Down::Bottom => anchor.at.y.saturating_sub(menu.height),
    };
    let floor = bounds.floor(anchor.at.y);
    let y = if below.saturating_add(menu.height) > floor { anchor.at.y.saturating_sub(menu.height) } else { below };
    let base = Point { x, y };
    if !bounds.holds(base, menu, floor) {
        return Err(OffScreen);
    }
    if !overlaps(base, menu, area) {
        return Ok(base);
    }
    let (after, before, flipped) = if vertical {
        (Point { x, y: area.bottom }, Point { x, y: area.top.saturating_sub(menu.height) }, anchor.down == Down::Bottom)
    } else {
        (Point { x: area.right, y }, Point { x: area.left.saturating_sub(menu.width), y }, anchor.across == Across::Right)
    };
    let order = if flipped { [before, after] } else { [after, before] };
    order.into_iter().find(|at| bounds.holds(*at, menu, floor)).ok_or(OffScreen)
}
