//! ウィンドウの席 (クライアントの場所と、見えるか) と、ウィンドウの表。
//!
//! どちらも gdi32 の面の表 ([`WindowSurfaces`]) と一緒でなければ替えられない。席の欄と表の出し入れはこのファイルの外から見えず、替える関数は
//! どれも面の表を受け取るので、ウィンドウだけを動かして、描く所が前のままになることは起こらない。

use sake_geom::{Point, Size};
use sake_ordered::BTreeMap;

use sake_save::Save;

use super::api::WS_VISIBLE;
use super::family::Family;
use super::roles::Birth;
use super::{Hwnd, Rect, User, Window};
use sake_gdi32::surface::{Area, Region};
use sake_gdi32::windowed::{Reach, WindowSurfaces};

/// クライアントの場所と、見えるか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Seat {
    /// 画面の座標のクライアントの長方形。
    client: Rect,
    /// 見えるか (WS_VISIBLE)。
    visible: bool,
}

impl Seat {
    /// これから表に入れるウィンドウの席。
    #[must_use]
    pub(super) const fn new(client: Rect, visible: bool) -> Seat {
        Seat { client, visible }
    }
}

impl Window {
    /// 画面の座標のクライアントの長方形。
    #[must_use]
    pub const fn client(&self) -> Rect {
        self.seat.client
    }

    /// 自分は見えるか (WS_VISIBLE)。親は見ない。
    #[must_use]
    pub const fn visible(&self) -> bool {
        self.seat.visible
    }
}

/// ウィンドウの表。読むのは普通の表と同じ。
#[derive(Debug, Default, Save)]
pub struct WindowTable(BTreeMap<Hwnd, Window>);

impl core::ops::Deref for WindowTable {
    type Target = BTreeMap<Hwnd, Window>;

    fn deref(&self) -> &BTreeMap<Hwnd, Window> {
        &self.0
    }
}

impl<'a> IntoIterator for &'a WindowTable {
    type Item = (&'a Hwnd, &'a Window);
    type IntoIter = sake_ordered::Iter<'a, Hwnd, Window>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl WindowTable {
    /// ウィンドウ `hwnd` を変えるために借りる。
    pub fn get_mut(&mut self, hwnd: Hwnd) -> Option<&mut Window> {
        self.0.get_mut(&hwnd)
    }
}

impl User {
    /// 作ったウィンドウ `window` を、面と一緒に表の `hwnd` に入れる。
    ///
    /// # 契約
    /// - 後: 表に入り、gdi32 の面の表にも同じ場所の描いていない面がある @test(the_surfaces_follow_the_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Window, Birth))]
    pub(super) fn open(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, window: Window, birth: Birth) {
        let parent = match window.family {
            Family::Child { parent, .. } => Some(parent),
            Family::Top | Family::Owned { .. } => None,
        };
        surfaces.open(hwnd, parent, window.client(), if window.visible() { Reach::Shown } else { Reach::Hidden });
        self.windows.0.insert(hwnd, window);
        self.roles.put(hwnd, birth.role);
        self.words.reserve(hwnd, birth.extra);
        self.marks.set_cues_hidden(hwnd, birth.cues_hidden);
        self.marks.set_size_pending(hwnd, birth.size_pending);
        self.paints.open(hwnd);
        self.see_family(surfaces, hwnd);
    }

    /// ウィンドウ `hwnd` を、面と一緒に表から外す。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None` で何も変えない
    /// - 後: 外したウィンドウ。gdi32 の面も無い @test(the_surfaces_follow_the_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd) -> Option<Window>)]
    pub(super) fn close(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd) -> Option<Window> {
        surfaces.close(hwnd);
        let closed = self.windows.0.remove(&hwnd)?;
        self.paints.close(hwnd);
        if let Family::Child { parent, .. } = closed.family {
            self.see_family(surfaces, parent);
        }
        Some(closed)
    }

    /// ウィンドウ `hwnd` が見えるかと、様式の WS_VISIBLE と、gdi32 の面が描けるかを一緒に替え、そのウィンドウを返す。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None` で何も変えない
    /// - 後: 見えるかと WS_VISIBLE は `reach` が [`Reach::Shown`] かで、他の様式は変わらない @test(sake::guests restyle::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Reach) -> Option<&mut Window>)]
    pub(super) fn set_visible(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, reach: Reach) -> Option<&mut Window> {
        let window = self.windows.get_mut(hwnd)?;
        surfaces.show(hwnd, reach);
        window.seat.visible = reach == Reach::Shown;
        if window.seat.visible {
            window.style |= WS_VISIBLE;
        } else {
            window.style &= !WS_VISIBLE;
        }
        self.see_family(surfaces, hwnd);
        self.windows.get_mut(hwnd)
    }

    /// ウィンドウ `hwnd` の長方形とクライアントを替え、子孫を同じだけクライアントの左上と共に動かす (子の長方形も画面の座標で持つ)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、動かした座標が 32 ビットを超えれば `None` で何も変えない
    /// - 後: 長方形が `window`・`client` で、子孫はクライアントの左上の動いた分だけ動き、gdi32 の面も同じ所へ移る ([`WindowSurfaces::place`])、枠の層があれば長方形も移る ([`WindowSurfaces::place_frame`]) @test(placing_a_window_carries_its_children) @test(sake::guests windc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Rect, Rect) -> Option<()>)]
    pub(super) fn place(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, window: Rect, client: Rect) -> Option<()> {
        let old = self.windows.get(&hwnd)?.client();
        let (across, down) = (client.left.checked_sub(old.left)?, client.top.checked_sub(old.top)?);
        let mut places = vec![(hwnd, window, client)];
        for child in super::family::descendants(self, hwnd) {
            let entry = self.windows.get(&child)?;
            places.push((child, entry.window.moved(Point { x: across, y: down })?, entry.client().moved(Point { x: across, y: down })?));
        }
        for (target, window, client) in places {
            self.put(surfaces, target, window, client);
        }
        self.see_family(surfaces, hwnd);
        Some(())
    }

    /// 作成の途中のウィンドウ `hwnd` の初めの WM_NCCALCSIZE の答えを置く。子孫は、作ったときの画面の位置のまま動かさない。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None` で何も変えない
    /// - 後: 長方形が `window`・`client` で、子孫は動かない @test(sake::guests childwinw::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Rect, Rect) -> Option<()>)]
    pub(super) fn settle(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, window: Rect, client: Rect) -> Option<()> {
        self.windows.get(&hwnd)?;
        self.put(surfaces, hwnd, window, client);
        self.see_family(surfaces, hwnd);
        Some(())
    }

    /// ウィンドウ一つの長方形とクライアントを書き、gdi32 の面と枠の層も移す。
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Rect, Rect))]
    fn put(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, window: Rect, client: Rect) {
        if let Some(entry) = self.windows.get_mut(hwnd) {
            entry.window = window;
            entry.seat.client = client;
            surfaces.place(hwnd, client);
            surfaces.place_frame(hwnd, window);
        }
    }

    /// ウィンドウ `hwnd` の席の変化が描ける所を変えうるウィンドウ (子なら親とその子孫、他は自分と子孫) の描ける所を、面の表へ書き直す。
    /// 前に得た DC も、これで後から変わる子を切り抜く (Windows 実機 guest/dcclip.golden)。
    fn see_family(&self, surfaces: &mut WindowSurfaces, hwnd: Hwnd) {
        let top = match self.windows.get(&hwnd).map(|window| window.family) {
            Some(Family::Child { parent, .. }) => parent,
            _ => hwnd,
        };
        for at in std::iter::once(top).chain(super::family::descendants(self, top)) {
            surfaces.see(at, super::needs::visible_part(self, at));
        }
    }

    /// ウィンドウ `hwnd` のクライアントの全体 (子のウィンドウは先祖のクライアントの中の所) と、見える子孫の見える所を更新の領域にして消去を求める。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None` で何も変えない
    /// - 後: ウィンドウと見える子孫の全てが描き直しを待つ @test(sake::guests bootdlg::the_default_host_matches_windows)
    pub(super) fn invalidate_family(&mut self, hwnd: Hwnd) -> Option<()> {
        let client = self.windows.get(&hwnd)?.client();
        self.paints.get_mut(hwnd)?.renew(client);
        // 子は先祖のクライアントの外が描けない。見える所の無い子は描き直さない (guest/showpopup.golden の button)。
        if let Some(area) = self.child_area(hwnd)
            && let Some(paint) = self.paints.get_mut(hwnd)
        {
            paint.erase = !area.is_empty();
            paint.update.replace(Region::rect(area));
        }
        for child in super::family::descendants(self, hwnd) {
            if let Some(area) = self.child_area(child).filter(|area| !area.is_empty())
                && let Some(entry) = self.paints.get_mut(child)
            {
                entry.update.replace(Region::rect(area));
                entry.erase = true;
            }
        }
        Some(())
    }

    /// ウィンドウ `hwnd` のいちばん上の親 (親の無いウィンドウは自分)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか、先祖のどれかが無ければ `None`
    /// - 後: 親を辿った先の、親の無いウィンドウ @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn root(&self, hwnd: Hwnd) -> Option<Hwnd> {
        let mut at = hwnd;
        loop {
            match self.windows.get(&at)?.family {
                Family::Top | Family::Owned { .. } => return Some(at),
                Family::Child { parent, .. } => at = parent,
            }
        }
    }

    /// 子のウィンドウ `hwnd` のクライアントのうち描ける所 (子のクライアントの座標): 全ての先祖のクライアントの中。隠れた子は空。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウか、親の無いウィンドウ (描ける範囲を狭めない) なら `None`
    /// - 後: 自分か先祖のどれかが隠れていれば空、他は子のクライアントと全ての先祖のクライアントの重なり @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn child_area(&self, hwnd: Hwnd) -> Option<Area> {
        let window = self.windows.get(&hwnd)?;
        let Family::Child { parent, .. } = window.family else { return None };
        if !super::family::shown(self, hwnd) {
            return Some(Area::at(Point { x: 0, y: 0 }, Size { width: 0, height: 0 }));
        }
        let (left, top) = (i64::from(window.client().left), i64::from(window.client().top));
        let (width, height) = window.client().size();
        let mut area = Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) });
        let mut above = Some(parent);
        while let Some(entry) = above.and_then(|next| self.windows.get(&next)) {
            let (width, height) = entry.client().size();
            let origin = (i64::from(entry.client().left).saturating_sub(left), i64::from(entry.client().top).saturating_sub(top));
            area = area.intersect(Area::at(Point { x: origin.0, y: origin.1 }, Size { width: i64::from(width), height: i64::from(height) }));
            above = match entry.family {
                Family::Child { parent, .. } => Some(parent),
                Family::Top | Family::Owned { .. } => None,
            };
        }
        Some(area)
    }
}

#[cfg(test)]
pub(super) mod tests;
