//! ウィンドウの面の表: 画素と、ウィンドウの DC が描ける所。
//!
//! ウィンドウを作る・動かす・見せる・隠す・壊すのは user32 で、その度にこの表へ書く。gdi32 と、面へ描く DLL (DirectDraw・Direct3D・
//! DXGI・動画) は、この表だけを見て描き、ホストへ見せる。user32 のウィンドウの表は見ない。
//!
//! 子のウィンドウは自分の面を持たず、いちばん上の親の面に描く ([`shared`])。面の画素はこのモジュールの外から見えないので、どの描き方も
//! [`WindowSurfaces::draw`]・[`WindowSurfaces::cover`]・[`WindowSurfaces::hang_over`] を通り、子の面だけに書いて画面に出ないことは起こらない。

use sake_ordered::BTreeMap;

use sake_save::Save;

use self::frame::FrameLayer;
use self::refresh::Refresh;
use crate::shared::{Nested, Shared};
use crate::surface::Region;
use sake_geom::Rect;
use sake_host::Shown;
use sake_host::screen::Screen;
use sake_winapi::args::Hwnd;

mod area;
mod borrow;
mod frame;
pub mod layered;
mod outline;
mod pixels;
mod present;
pub mod refresh;
pub mod written;

pub use borrow::Borrowing;

/// ウィンドウが自分では見えるか (親は別に見る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Reach {
    /// 見える。
    Shown,
    /// 隠れている。
    Hidden,
    /// 様式の書き換えで (WS_VISIBLE だけを外して) 隠れ、前に得た DC ではまだ描ける (Windows 実機 guest/restyle.golden)。
    StyleHidden,
    /// 様式の書き換えで隠れ、その後で置き直すか GetDC を呼んだので、もう描けない。
    StyleSettled,
}

/// DC が描くウィンドウの部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// クライアント (GetDC・BeginPaint の DC)。
    Client(Hwnd),
    /// 枠を含むウィンドウの全体 (GetWindowDC の DC)。
    Whole(Hwnd),
}

impl Pane {
    /// この部分を持つウィンドウ。
    #[must_use]
    pub const fn window(self) -> Hwnd {
        match self {
            Pane::Client(hwnd) | Pane::Whole(hwnd) => hwnd,
        }
    }
}

/// 一つのウィンドウの面。
#[derive(Debug, Save)]
struct WindowSurface {
    /// 画面の座標のクライアントの長方形。
    client: Rect<i32>,
    /// 子なら親。
    parent: Option<Hwnd>,
    /// 見えるか。
    reach: Reach,
    /// 画素。子は使わない。
    canvas: Shown,
    /// 前にホストへ見せてから面へ描いたか。
    drawn: bool,
    /// クライアントのうち描ける所 (クライアントの座標)。狭める物 (子の見える範囲と、WS_CLIPCHILDREN の見える子) が無ければ `None`。
    seen: Option<Region>,
    /// GDI で描いた文字の覚え。
    written: Vec<written::Written>,
    /// このウィンドウの DC が面を借りる親 (CS_PARENTDC の子)。
    lender: Option<Hwnd>,
}

/// ウィンドウの面の表と、画面。
#[derive(Debug, Save)]
pub struct WindowSurfaces {
    /// 今の画面の大きさ。
    screen: Screen,
    /// ウィンドウごとの面。
    windows: BTreeMap<Hwnd, WindowSurface>,
    /// 済ませた画面の書き換え。
    refresh: Refresh,
    /// GetWindowDC を得たウィンドウの枠の層 (得ていないウィンドウには場所を取らない)。
    frames: BTreeMap<Hwnd, FrameLayer>,
    /// 領域 (SetWindowRgn) のあるいちばん上のウィンドウの、画面に在る所 (クライアントの座標)。
    shapes: BTreeMap<Hwnd, Region>,
    /// 重ねるいちばん上のウィンドウの指定。
    layers: layered::Layers,
}

impl WindowSurfaces {
    /// 大きさ `screen` の画面の、ウィンドウの無い表。
    #[must_use]
    pub fn new(screen: Screen) -> WindowSurfaces {
        WindowSurfaces { screen, windows: BTreeMap::new(), refresh: Refresh::default(), frames: BTreeMap::new(), shapes: BTreeMap::new(), layers: layered::Layers::default() }
    }

    /// 今の画面の大きさ。
    #[must_use]
    pub const fn screen(&self) -> Screen {
        self.screen
    }

    /// 画面の大きさを `screen` に替えた。
    pub const fn switch(&mut self, screen: Screen) {
        self.screen = screen;
    }

    /// ウィンドウ `hwnd` の面の親を `parent` にする (SetParent)。面の無いウィンドウは何もしない。
    pub fn adopt(&mut self, hwnd: Hwnd, parent: Hwnd) {
        if let Some(surface) = self.windows.get_mut(&hwnd) {
            surface.parent = Some(parent);
        }
    }

    /// 作ったウィンドウ `hwnd` の、まだ描いていない面を足す。子なら `parent` は親。
    pub fn open(&mut self, hwnd: Hwnd, parent: Option<Hwnd>, client: Rect<i32>, reach: Reach) {
        self.windows.insert(hwnd, WindowSurface { client, parent, reach, canvas: Shown::default(), drawn: false, seen: None, written: Vec::new(), lender: None });
    }

    /// 壊したウィンドウ `hwnd` の面を捨てる。
    pub fn close(&mut self, hwnd: Hwnd) {
        self.windows.remove(&hwnd);
        self.frames.remove(&hwnd);
        self.shapes.remove(&hwnd);
        self.layers.close(hwnd);
    }

    /// ウィンドウ `hwnd` のクライアントを `client` へ移した。描いてある画素は左上をそろえて残し、様式の書き換えで隠したウィンドウの前に得た
    /// DC の描ける範囲は空にする。
    ///
    /// # 契約
    /// - 後: 場所が `client` で、大きさが変わっていれば画素を並べ直した ([`Shown::reflow`])。無いウィンドウでは何も変えない @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hwnd, Rect<i32>))]
    pub fn place(&mut self, hwnd: Hwnd, client: Rect<i32>) {
        if let Some(window) = self.windows.get_mut(&hwnd) {
            let [from, to] = [window.client, client].map(|area| <[u32; 2]>::from(area.size()).into());
            window.canvas.reflow(from, to);
            window.client = client;
        }
        self.settle(hwnd);
    }

    /// ウィンドウ `hwnd` の全体に描けるように、画面の座標のウィンドウの長方形 `window` の枠の層を持たせる。子のウィンドウは
    /// 枠が親の面の中にあるので持てず、偽。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか子なら偽で何も変えない
    /// - 後: 枠の層があり、長方形は `window` @test(sake::guests windc::the_default_host_matches_windows)
    pub fn frame(&mut self, hwnd: Hwnd, window: Rect<i32>) -> bool {
        if self.windows.get(&hwnd).is_none_or(|surface| surface.parent.is_some()) {
            return false;
        }
        match self.frames.get_mut(&hwnd) {
            Some(layer) => layer.place(window),
            None => drop(self.frames.insert(hwnd, FrameLayer::new(window))),
        }
        true
    }

    /// ウィンドウ `hwnd` を移した。枠の層があれば、画面の座標のウィンドウの長方形を `window` にする。
    ///
    /// # 契約
    /// - 後: 枠の層の長方形は `window`。層の無いウィンドウでは何も変えない @test(sake::guests windc::the_default_host_matches_windows)
    pub fn place_frame(&mut self, hwnd: Hwnd, window: Rect<i32>) {
        let Some(layer) = self.frames.get_mut(&hwnd) else { return };
        layer.place(window);
    }

    /// ウィンドウ `hwnd` が見えるかを `reach` にする。
    ///
    /// # 契約
    /// - 後: 見えるかは `reach`。無いウィンドウでは何も変えない @test(sake::guests restyle::the_default_host_matches_windows)
    pub fn show(&mut self, hwnd: Hwnd, reach: Reach) {
        if let Some(window) = self.windows.get_mut(&hwnd) {
            window.reach = reach;
        }
    }

    /// ウィンドウ `hwnd` のクライアントのうち描ける所を `seen` にする (`None` なら狭めない)。
    ///
    /// # 契約
    /// - 後: 描ける所は `seen`。無いウィンドウでは何も変えない @test(sake::guests dcclip::the_default_host_matches_windows)
    pub fn see(&mut self, hwnd: Hwnd, seen: Option<Region>) {
        if let Some(window) = self.windows.get_mut(&hwnd) {
            window.seen = seen;
        }
    }

    /// ウィンドウ `hwnd` のクライアントのうち描ける所 ([`WindowSurfaces::see`])。
    #[must_use]
    pub fn seen(&self, hwnd: Hwnd) -> Option<&Region> {
        self.windows.get(&hwnd)?.seen.as_ref()
    }

    /// ウィンドウ `hwnd` の DC の描ける範囲を作り直した。
    ///
    /// # 契約
    /// - 後: 様式の書き換えで隠したウィンドウは、隠れたまま、前に得た DC でも描けない。他は変わらない @test(sake::guests restyle::the_default_host_matches_windows)
    pub fn settle(&mut self, hwnd: Hwnd) {
        if self.keeps_dc(hwnd) {
            self.show(hwnd, Reach::StyleSettled);
        }
    }

    /// ウィンドウ `hwnd` は様式の書き換えで隠れていて、前に得た DC でまだ描けるか。
    #[must_use]
    pub fn keeps_dc(&self, hwnd: Hwnd) -> bool {
        self.reach(hwnd) == Some(Reach::StyleHidden)
    }

    /// ウィンドウ `hwnd` は様式の書き換えで隠れているか。
    #[must_use]
    pub fn style_hidden(&self, hwnd: Hwnd) -> bool {
        matches!(self.reach(hwnd), Some(Reach::StyleHidden | Reach::StyleSettled))
    }

    /// ウィンドウ `hwnd` が自分では見えるか。無ければ `None`。
    fn reach(&self, hwnd: Hwnd) -> Option<Reach> {
        self.windows.get(&hwnd).map(|window| window.reach)
    }

    /// ウィンドウ `hwnd` のいちばん上の親 (親の無いウィンドウは自分)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか、先祖のどれかが無ければ `None`
    /// - 後: 親を辿った先の、親の無いウィンドウ @test(sake::guests ctlpaint::the_default_host_matches_windows)
    fn root(&self, hwnd: Hwnd) -> Option<Hwnd> {
        let mut at = hwnd;
        while let Some(parent) = self.windows.get(&at)?.parent {
            at = parent;
        }
        Some(at)
    }

    /// ウィンドウ `hwnd` の、いちばん上の親と、子ならその面の中の場所。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか、先祖のどれかが無ければ `None`
    /// - 後: 親の無いウィンドウの場所は `None` (自分の面へ描く) @test(sake::guests ctlpaint::the_default_host_matches_windows)
    fn shared(&self, hwnd: Hwnd) -> Option<(Hwnd, Option<Shared>)> {
        let root = self.root(hwnd)?;
        if root == hwnd {
            return Some((root, None));
        }
        let (child, parent) = (self.windows.get(&hwnd)?.client, self.windows.get(&root)?.client);
        Some((root, Some(Shared::within(Nested { parent, child }))))
    }
}

#[cfg(test)]
mod tests;
