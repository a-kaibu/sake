//! 親の面を借りて描く子の DC (クラスの様式 CS_PARENTDC、Windows 実機 guest/parentdc.golden)。

use sake_geom::Point;
use sake_winapi::args::Hwnd;

use super::{Pane, WindowSurfaces};
use crate::surface::{Area, Region};

/// 子の DC が借りている親の面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Borrowing {
    /// 面を貸す親。
    pub into: Hwnd,
    /// 親のクライアントの中の、子のクライアントの左上。
    pub by: Point<i32>,
}

impl WindowSurfaces {
    /// ウィンドウ `hwnd` のクライアントの DC が借りる面を、親 `lender` のクライアントにする (`None` なら自分の面)。
    ///
    /// # 契約
    /// - 後: 借りる親は `lender`。無いウィンドウでは何も変えない @test(a_borrowing_child_draws_within_its_parent)
    pub fn lend_to(&mut self, hwnd: Hwnd, lender: Option<Hwnd>) {
        if let Some(window) = self.windows.get_mut(&hwnd) {
            window.lender = lender;
        }
    }

    /// ウィンドウ `hwnd` のクライアントの DC に、面を借りる親があるか (描けるかは見ない)。
    #[must_use]
    pub fn lends_to(&self, hwnd: Hwnd) -> bool {
        self.windows.get(&hwnd).is_some_and(|window| window.lender.is_some())
    }

    /// ウィンドウ `hwnd` のクライアントの DC が借りている面。自分の描ける面が無いか、親の面を借りていなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 借りる親の無いウィンドウ、親が無くなったウィンドウ、描けないウィンドウは `None`
    /// - 後: 親と、親のクライアントの中の子の左上 @test(a_borrowing_child_draws_within_its_parent)
    #[must_use]
    pub fn borrowing(&self, hwnd: Hwnd) -> Option<Borrowing> {
        let into = self.windows.get(&hwnd)?.lender?;
        if self.layout(Pane::Client(hwnd)).bounds().is_empty() {
            return None;
        }
        let (parent, child) = (self.rect(Pane::Client(into))?, self.rect(Pane::Client(hwnd))?);
        Some(Borrowing { into, by: Point { x: child.left.wrapping_sub(parent.left), y: child.top.wrapping_sub(parent.top) } })
    }

    /// ウィンドウ `hwnd` のクライアントの DC の面の範囲 (そのウィンドウの座標)。借りていれば親の面の全体、他は自分の面。
    ///
    /// # 契約
    /// - 後: 借りているときは親の [`WindowSurfaces::area`] を子の座標にしたもの、他は自分の [`WindowSurfaces::area`] @test(a_borrowing_child_draws_within_its_parent)
    #[must_use]
    pub fn reach_of(&self, hwnd: Hwnd) -> Area {
        match self.borrowing(hwnd) {
            Some(Borrowing { into, by }) => self.area(Pane::Client(into)).shift(sake_raster::geom::Point { x: i64::from(by.x).saturating_neg(), y: i64::from(by.y).saturating_neg() }),
            None => self.area(Pane::Client(hwnd)),
        }
    }

    /// 借りる親の面へ描くときの切り抜き `region` (子の座標) を、親の座標にしたもの。
    ///
    /// # 契約
    /// - 後: `region` の全ての点に `by` を足した領域 @test(a_borrowing_child_draws_within_its_parent)
    #[must_use]
    pub fn moved_to_lender(borrowing: Borrowing, region: &Region) -> Region {
        region.offset(sake_raster::geom::Point { x: i64::from(borrowing.by.x), y: i64::from(borrowing.by.y) })
    }
}

#[cfg(test)]
mod tests;
