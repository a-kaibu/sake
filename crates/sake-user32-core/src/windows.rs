//! ウィンドウの表と、表と親子だけで決まる問い (見えるか、子孫、描ける所)。
//!
//! 表の出し入れと席 (クライアントの場所と、見えるか) の変化は、gdi32 の面の表 ([`WindowSurfaces`]) を受け取る関数だけで行うので、
//! ウィンドウだけを動かして、描く所が前のままになることは起こらない。

mod owned;
#[cfg(kani)]
mod proofs;
mod area;
mod covered;
mod shape;
#[cfg(test)]
mod tests;

use sake_gdi32_core::windowed::{Reach, WindowSurfaces};
use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::styles::{WS_CLIPCHILDREN, WS_VISIBLE};
use crate::window::{Family, NewWindow, Window};
use crate::winframe::WS_EX_LAYERED;

/// ウィンドウの表。読むのは普通の表と同じ。
#[derive(Debug, Default, Save)]
pub struct Windows(BTreeMap<Hwnd, Window>, shape::Shapes);

impl core::ops::Deref for Windows {
    type Target = BTreeMap<Hwnd, Window>;

    fn deref(&self) -> &BTreeMap<Hwnd, Window> {
        &self.0
    }
}

impl<'a> IntoIterator for &'a Windows {
    type Item = (&'a Hwnd, &'a Window);
    type IntoIter = sake_ordered::Iter<'a, Hwnd, Window>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// [`Windows::shown`] の一段の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// 見える。
    Yes,
    /// 見えない。
    No,
    /// 親を見る。
    Up(Hwnd),
}

/// 見えるかの一段: ウィンドウの見えるかと家族から。
///
/// # 契約
/// - 後: 無いか隠れていれば `No`、見える親の無いウィンドウは `Yes`、見える子は親を見る `Up` (Windows 実機 guest/dialog.golden の dlg.visible と子の visible) @kani(user_family_shown_step) @test(a_window_is_shown_when_every_ancestor_is)
const fn shown_step(window: Option<(bool, Family)>) -> Shown {
    match window {
        None | Some((false, _)) => Shown::No,
        Some((true, Family::Top | Family::Owned { .. })) => Shown::Yes,
        Some((true, Family::Child { parent, .. })) => Shown::Up(parent),
    }
}

/// `children` を後ろから `pending` に積む (前の子から先に取り出す)。
fn push_reversed(pending: &mut Vec<Hwnd>, children: &[Hwnd]) {
    for child in children.iter().rev() {
        pending.push(*child);
    }
}

impl Windows {
    /// ウィンドウ `hwnd` を変えるために借りる。
    pub fn get_mut(&mut self, hwnd: Hwnd) -> Option<&mut Window> {
        self.0.get_mut(&hwnd)
    }

    /// 作るウィンドウ `new` を、面と一緒に表の `hwnd` に入れる。親の子の並びは変えない。
    ///
    /// # 契約
    /// - 後: 表に入り、gdi32 の面の表にも同じ場所の描いていない面がある @test(the_surfaces_follow_the_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, NewWindow))]
    pub fn open(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, new: NewWindow) {
        let window = Window::from(new);
        let parent = match window.family {
            Family::Child { parent, .. } => Some(parent),
            Family::Top | Family::Owned { .. } => None,
        };
        surfaces.open(hwnd, parent, window.client(), if window.visible() { Reach::Shown } else { Reach::Hidden });
        surfaces.layer(hwnd, window.ex_style & WS_EX_LAYERED != 0);
        self.0.insert(hwnd, window);
        surfaces.veil(hwnd, self.veiled(hwnd));
        self.see_family(surfaces, hwnd);
    }

    /// ウィンドウ `hwnd` を、面と一緒に表から外して返す。親の子の並びは変えない。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None` で何も変えない
    /// - 後: 外したウィンドウ。gdi32 の面も無い @test(the_surfaces_follow_the_windows)
    #[must_use]
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd) -> Option<Window>)]
    pub fn close(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd) -> Option<Window> {
        surfaces.close(hwnd);
        let closed = self.0.remove(&hwnd)?;
        self.1.forget(hwnd);
        if let Family::Child { parent, .. } = closed.family {
            self.see_family(surfaces, parent);
        }
        Some(closed)
    }

    /// ウィンドウ `hwnd` が見えるかと、様式の WS_VISIBLE と、gdi32 の面が描けるかを一緒に替え、そのウィンドウを返す。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None` で何も変えない
    /// - 後: 見えるかと WS_VISIBLE は `reach` が [`Reach::Shown`] かで、他の様式は変わらない @test(the_surfaces_follow_the_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Reach) -> Option<&mut Window>)]
    pub fn set_visible(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, reach: Reach) -> Option<&mut Window> {
        let window = self.0.get_mut(&hwnd)?;
        surfaces.show(hwnd, reach);
        window.seat.visible = reach == Reach::Shown;
        if window.seat.visible {
            window.style |= WS_VISIBLE;
        } else {
            window.style &= !WS_VISIBLE;
        }
        self.see_family(surfaces, hwnd);
        self.0.get_mut(&hwnd)
    }

    /// ウィンドウ `hwnd` の長方形とクライアントを替え、子孫を同じだけクライアントの左上と共に動かす (子の長方形も画面の座標で持つ)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、動かした座標が 32 ビットを超えれば `None` で何も変えない
    /// - 後: 長方形が `window`・`client` で、子孫はクライアントの左上の動いた分だけ動き、gdi32 の面も同じ所へ移る ([`WindowSurfaces::place`])、枠の層があれば長方形も移る ([`WindowSurfaces::place_frame`]) @test(placing_a_window_carries_its_children) @test(sake::guests windc::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Rect<i32>, Rect<i32>) -> Option<()>)]
    pub fn place(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, window: Rect<i32>, client: Rect<i32>) -> Option<()> {
        let old = self.0.get(&hwnd)?.client();
        let (across, down) = (client.left.checked_sub(old.left)?, client.top.checked_sub(old.top)?);
        let mut places = vec![(hwnd, window, client)];
        for child in self.descendants(hwnd) {
            let entry = self.0.get(&child)?;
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
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Rect<i32>, Rect<i32>) -> Option<()>)]
    pub fn settle(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, window: Rect<i32>, client: Rect<i32>) -> Option<()> {
        self.0.get(&hwnd)?;
        self.put(surfaces, hwnd, window, client);
        self.see_family(surfaces, hwnd);
        Some(())
    }

    /// ウィンドウ一つの長方形とクライアントを書き、gdi32 の面と枠の層も移す。
    #[flux_rs::spec(fn(&mut Self, &mut WindowSurfaces, Hwnd, Rect<i32>, Rect<i32>))]
    fn put(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd, window: Rect<i32>, client: Rect<i32>) {
        if let Some(entry) = self.0.get_mut(&hwnd) {
            entry.window = window;
            entry.seat.client = client;
            surfaces.place(hwnd, client);
            surfaces.place_frame(hwnd, window);
        }
    }

    /// ウィンドウ `hwnd` の席の変化が描ける所を変えうるウィンドウ (子なら親とその子孫、他は自分と子孫) の描ける所を、面の表へ書き直す。
    /// 前に得た DC も、これで後から変わる子を切り抜く (Windows 実機 guest/dcclip.golden)。
    pub fn see_family(&self, surfaces: &mut WindowSurfaces, hwnd: Hwnd) {
        let top = self.parent_of(hwnd).absent(Absent::NotFound, hwnd);
        for at in core::iter::once(top).chain(self.descendants(top)) {
            // 親の面を借りている子は、様式が借りない形になれば自分の面に戻す。
            if surfaces.lends_to(at) && self.lender(at).is_none() {
                surfaces.lend_to(at, None);
            }
            surfaces.see(at, if surfaces.lends_to(at) { self.lent_part(at) } else { self.visible_part(at) });
        }
    }

    /// 子のウィンドウ `hwnd` の親。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、子でなければ `None`
    /// - 後: 親 @test(a_window_is_shown_when_every_ancestor_is)
    #[must_use]
    pub fn parent_of(&self, hwnd: Hwnd) -> Option<Hwnd> {
        match self.0.get(&hwnd)?.family {
            Family::Child { parent, .. } => Some(parent),
            Family::Top | Family::Owned { .. } => None,
        }
    }

    /// `hwnd` が見えるか (IsWindowVisible): 自分の WS_VISIBLE と、親から上の全てが見える。
    ///
    /// # 契約
    /// - 後: 無いウィンドウは偽。他は自分と全ての先祖が見えれば真 @test(a_window_is_shown_when_every_ancestor_is)
    #[must_use]
    pub fn shown(&self, hwnd: Hwnd) -> bool {
        let mut at = hwnd;
        loop {
            match shown_step(self.0.get(&at).map(|window| (window.visible(), window.family))) {
                Shown::Yes => return true,
                Shown::No => return false,
                Shown::Up(parent) => at = parent,
            }
        }
    }

    /// `hwnd` の子孫 (親が先、兄弟は子の並びの順)。
    ///
    /// # 契約
    /// - 後: 子の並びを辿って届くウィンドウの全て (`hwnd` は含まない)。無いウィンドウなら空 @test(a_window_is_shown_when_every_ancestor_is)
    #[must_use]
    pub fn descendants(&self, hwnd: Hwnd) -> Vec<Hwnd> {
        let mut found = Vec::new();
        let mut pending: Vec<Hwnd> = Vec::new();
        if let Some(window) = self.0.get(&hwnd) {
            push_reversed(&mut pending, &window.children);
        }
        while let Some(next) = pending.pop() {
            found.push(next);
            if let Some(window) = self.0.get(&next) {
                push_reversed(&mut pending, &window.children);
            }
        }
        found
    }

    /// `hwnd` の子孫のうち、`hwnd` が見えれば見えるもの (親が先)。
    ///
    /// # 契約
    /// - 後: `hwnd` までの全ての親と自分が見える子孫を、[`Self::descendants`] の順に並べたもの @test(a_window_is_shown_when_every_ancestor_is)
    #[must_use]
    pub fn visible_descendants(&self, hwnd: Hwnd) -> Vec<Hwnd> {
        let mut seen: Vec<Hwnd> = Vec::new();
        for child in self.descendants(hwnd) {
            let above = self.parent_of(child).is_some_and(|parent| parent == hwnd || seen.contains(&parent));
            if above && self.0.get(&child).is_some_and(Window::visible) {
                seen.push(child);
            }
        }
        seen
    }

    /// `hwnd` の描いたものが上に載る、画面に見える子孫 (WS_CLIPCHILDREN のウィンドウの子から先は含まない) を、[`Self::descendants`] の順に。
    ///
    /// # 契約
    /// - 後: `hwnd` から WS_CLIPCHILDREN の無い見えるウィンドウだけを通って届く、見える子孫 (`hwnd` は含まない)。無いウィンドウなら空 @test(a_window_is_shown_when_every_ancestor_is) @test(sake::guests clipchild::the_default_host_matches_windows)
    #[must_use]
    pub fn overdrawn(&self, hwnd: Hwnd) -> Vec<Hwnd> {
        let mut found = Vec::new();
        let mut pending: Vec<Hwnd> = vec![hwnd];
        while let Some(next) = pending.pop() {
            let Some(window) = self.0.get(&next).filter(|window| window.visible()) else { continue };
            if next != hwnd {
                found.push(next);
            }
            if window.style & WS_CLIPCHILDREN == 0 {
                push_reversed(&mut pending, &window.children);
            }
        }
        found
    }
}

impl crate::send::Windows for Windows {
    fn thread_of(&self, hwnd: Hwnd) -> Option<kome::ThreadId> {
        self.0.get(&hwnd).map(|window| window.thread)
    }
}
