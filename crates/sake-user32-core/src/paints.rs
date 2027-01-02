//! ウィンドウごとの描き直しの状態: 更新の領域、背景の消去の要否と結果、枠の用意の段階。
//!
//! 生きているウィンドウは一つずつ覚えを持つ ([`Paints::open`] と [`Paints::close`] はウィンドウの表への出し入れと一緒に呼ぶ)。無い
//! ウィンドウの覚えは読めも作れもしない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};
use sake_gdi32_core::surface::{Area, Region};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::border::Border;
use crate::update::Update;

/// 一つのウィンドウの描き直しの状態。
#[derive(Debug, Default, PartialEq, Eq, Save)]
pub struct Paint {
    /// 更新の領域 (クライアントの座標)。空でなければ WM_PAINT を作る。
    pub update: Update,
    /// 次の BeginPaint が WM_ERASEBKGND を送るか (InvalidateRect の bErase、見せたとき)。
    pub erase: bool,
    /// 最後の WM_ERASEBKGND が 0 を返したか (BeginPaint の fErase。消せば外れる)。
    pub unerased: bool,
    /// 枠の用意の段階。
    pub border: Border,
}

impl Paint {
    /// クライアント (画面の座標の `client`) の全体を更新の領域にして消去を求める。
    ///
    /// # 契約
    /// - 後: 更新の領域はクライアントの全体、消去を求める @test(uncovering_and_releasing_follow_the_client)
    pub fn renew(&mut self, client: Rect<i32>) {
        let Size { width, height } = client.size();
        self.update.replace(Region::rect(Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) })));
        self.erase = true;
    }

    /// 上にあったウィンドウが消えたか現れた長方形 `rect` (画面の座標) の、クライアント `client` の中の描き直しを求める。
    ///
    /// # 契約
    /// - 後: `rect` のクライアントの中の部分を更新の領域に足し、空でなければ消去を求める @test(uncovering_and_releasing_follow_the_client)
    pub fn uncover(&mut self, client: Rect<i32>, rect: Rect<i32>) {
        let origin = Point { x: client.left, y: client.top };
        let area = local(rect, origin).intersect(local(client, origin));
        self.update.add(area);
        self.erase |= !area.is_empty();
    }

    /// 上にあるウィンドウ (画面の座標の `rect`) が自分で描くので、更新の領域がその下に収まれば空にする。`client` はこのウィンドウの
    /// クライアント。
    ///
    /// # 契約
    /// - 拒む: 更新の領域が `rect` の外にもあれば偽で、何も変えない
    /// - 後: 更新の領域が `rect` に収まるか元から空なら、空にして真 @test(uncovering_and_releasing_follow_the_client)
    pub fn release(&mut self, client: Rect<i32>, rect: Rect<i32>) -> bool {
        let Some(bounds) = self.update.bounds() else { return true };
        if bounds.intersect(local(rect, Point { x: client.left, y: client.top })) != bounds {
            return false;
        }
        self.update.take();
        self.erase = false;
        true
    }
}

/// 生きているウィンドウの描き直しの状態の表。
#[derive(Debug, Default, Save)]
pub struct Paints(BTreeMap<Hwnd, Paint>);

impl Paints {
    /// 作ったウィンドウ `hwnd` の、何も描き直さない状態を置く。
    ///
    /// # 契約
    /// - 後: 覚えは既定の状態 @test(the_entries_follow_opening_and_closing)
    pub fn open(&mut self, hwnd: Hwnd) {
        self.0.insert(hwnd, Paint::default());
    }

    /// ウィンドウ `hwnd` の状態を外す。
    ///
    /// # 契約
    /// - 後: 覚えは無い @test(the_entries_follow_opening_and_closing)
    pub fn close(&mut self, hwnd: Hwnd) {
        self.0.remove(&hwnd);
    }

    /// `hwnd` の状態。無いウィンドウなら `None`。
    ///
    /// # 契約
    /// - 後: 開いて閉じていないウィンドウだけにある @test(the_entries_follow_opening_and_closing)
    #[must_use]
    pub fn get(&self, hwnd: Hwnd) -> Option<&Paint> {
        self.0.get(&hwnd)
    }

    /// `hwnd` の状態を変えるために借りる。無いウィンドウなら `None` で、覚えは作らない。
    ///
    /// # 契約
    /// - 後: 開いて閉じていないウィンドウだけにある @test(the_entries_follow_opening_and_closing)
    pub fn get_mut(&mut self, hwnd: Hwnd) -> Option<&mut Paint> {
        self.0.get_mut(&hwnd)
    }
}

/// 画面の座標の長方形 `rect` の、`origin` を原点とする範囲。
///
/// # 契約
/// - 後: 画面の点が `rect` の中にあるのは、点から `origin` を引いた点が範囲の中にあるとき @kani(user_uncover_local)
#[must_use]
pub fn local(rect: Rect<i32>, origin: Point<i32>) -> Area {
    let side = |value: i32, origin: i32| i64::from(value).saturating_sub(i64::from(origin));
    Area { left: side(rect.left, origin.x), top: side(rect.top, origin.y), right: side(rect.right, origin.x), bottom: side(rect.bottom, origin.y) }
}

