//! 重なるウィンドウの出入りで変わる、下のウィンドウの更新の領域。

use sake_geom::{Point, Size};
use sake_gdi32::surface::{Area, Region};

use super::{Rect, Window};

impl Window {
    /// クライアントの全体を更新の領域にして消去を求める。
    ///
    /// # 契約
    /// - 後: 更新の領域はクライアントの全体、消去を求める @test(sake::guests bootdlg::the_default_host_matches_windows)
    /// - 変える: self.erase, self.update
    pub(super) fn renew(&mut self) {
        let (width, height) = self.client().size();
        self.update.replace(Region::rect(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) })));
        self.erase = true;
    }

    /// 上にあったウィンドウが消えたか現れた長方形 `rect` (画面の座標) の描き直しを求める。
    ///
    /// # 契約
    /// - 後: `rect` のクライアントの中の部分を更新の領域に足し、空でなければ消去を求める @test(sake::guests mcivideo::the_default_host_matches_windows)
    /// - 変える: self.erase, self.update
    pub(super) fn uncover(&mut self, rect: Rect) {
        let area = self.local(rect).intersect(self.local(self.client()));
        self.update.add(area);
        self.erase |= !area.is_empty();
    }

    /// 上にあるウィンドウ (画面の座標の `rect`) が自分で描くので、更新の領域がその下に収まれば空にする。
    ///
    /// # 契約
    /// - 拒む: 更新の領域が `rect` の外にもあれば偽で、何も変えない
    /// - 後: 更新の領域が `rect` に収まるか元から空なら、空にして真 @test(sake::guests childshow::the_default_host_matches_windows)
    /// - 変える: self.erase, self.update
    pub(super) fn release(&mut self, rect: Rect) -> bool {
        let Some(bounds) = self.update.bounds() else { return true };
        if bounds.intersect(self.local(rect)) != bounds {
            return false;
        }
        self.update.take();
        self.erase = false;
        true
    }

    /// 画面の座標の長方形 `rect` の、このウィンドウのクライアントの座標の範囲。
    ///
    /// # 契約
    /// - 後: [`local`] にクライアントの左上を渡した範囲 @test(sake::guests childshow::the_default_host_matches_windows)
    fn local(&self, rect: Rect) -> Area {
        local(rect, (self.client().left, self.client().top))
    }
}

/// 画面の座標の長方形 `rect` の、`origin` を原点とする範囲。
///
/// # 契約
/// - 後: 画面の点が `rect` の中にあるのは、点から `origin` を引いた点が範囲の中にあるとき @kani(user_uncover_local)
///
/// 篩型で絞らない: 座標はどの値でも (64 ビットで引く)
pub(super) fn local(rect: Rect, (left, top): (i32, i32)) -> Area {
    let side = |value: i32, origin: i32| i64::from(value).saturating_sub(i64::from(origin));
    Area { left: side(rect.left, left), top: side(rect.top, top), right: side(rect.right, left), bottom: side(rect.bottom, top) }
}

#[cfg(kani)]
mod proofs;
