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
use self::shared::Shared;
use super::surface::{Area, Depth, Layout, Region};
use sake::end::End;
use sake_num::{Absent, OrAbsent};
use sake::host::{Frame, Border, Output, Shown};
use sake::run::Screen;
use sake::win::args::Hwnd;
use sake::win::geom::{Point, Rect, Size};
use sake::win::{Env, state};

mod frame;
pub mod refresh;
mod shared;
pub mod written;

/// 面の 1 画素のバイト数。
const PIXEL: usize = 4;

/// ウィンドウが自分では見えるか (親は別に見る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Reach {
    /// 見える。
    #[save(1)]
    Shown,
    /// 隠れている。
    #[save(2)]
    Hidden,
    /// 様式の書き換えで (WS_VISIBLE だけを外して) 隠れ、前に得た DC ではまだ描ける (Windows 実機 guest/restyle.golden)。
    #[save(3)]
    StyleHidden,
    /// 様式の書き換えで隠れ、その後で置き直すか GetDC を呼んだので、もう描けない。
    #[save(4)]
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
#[save(retired(7))]
struct WindowSurface {
    /// 画面の座標のクライアントの長方形。
    #[save(1)]
    client: Rect<i32>,
    /// 子なら親。
    #[save(2)]
    parent: Option<Hwnd>,
    /// 見えるか。
    #[save(3)]
    reach: Reach,
    /// 画素。子は使わない。
    #[save(4)]
    canvas: Shown,
    /// 前にホストへ見せてから面へ描いたか。
    #[save(5)]
    drawn: bool,
    /// クライアントのうち描ける所 (クライアントの座標)。狭める物 (子の見える範囲と、WS_CLIPCHILDREN の見える子) が無ければ `None`。
    #[save(6, absent = None)]
    seen: Option<Region>,
    /// GDI で描いた文字の覚え。
    #[save(8, absent = Vec::new())]
    written: Vec<written::Written>,
}

/// ウィンドウの面の表と、画面。
#[derive(Debug, Save)]
pub struct WindowSurfaces {
    /// 今の画面の大きさ。
    #[save(1)]
    screen: Screen,
    /// ウィンドウごとの面。
    #[save(2)]
    windows: BTreeMap<Hwnd, WindowSurface>,
    /// 済ませた画面の書き換え。
    #[save(3)]
    refresh: Refresh,
    /// GetWindowDC を得たウィンドウの枠の層 (得ていないウィンドウには場所を取らない)。
    #[save(4, absent = Default::default())]
    frames: BTreeMap<Hwnd, FrameLayer>,
}

/// 面の画素 `pixels` のうち範囲 `range`。面はまだ描かれていなければ短く、そのときの画素は作ったばかりの面の黒。
///
/// # 契約
/// - 後: `range` が面の中ならその画素、他は `range` の長さの 0 @test(a_child_draws_on_the_surface_the_host_sees)
fn painted(pixels: &[u8], range: core::ops::Range<usize>) -> Vec<u8> {
    let length = range.len();
    pixels.get(range).map(<[u8]>::to_vec).absent_with(Absent::Unset, || vec![0; length])
}

/// 長方形 `client` の面の並び (32 ビット、上から下への行)。
///
/// # 契約
/// - 拒む: 大きさが 0 か大きすぎれば `None`
/// - 後: `client` の大きさの、上から下への行の 32 ビットの面の並び @test(the_gui_scenario_matches_windows)
fn layout_of(client: Rect<i32>) -> Option<Layout> {
    let (width, height) = client.size();
    let width = i32::try_from(width).ok()?;
    let height = i32::try_from(height).ok()?;
    Layout::new(Size { width, height: height.checked_neg()? }, Depth::Rgb32)
}

impl WindowSurfaces {
    /// 大きさ `screen` の画面の、ウィンドウの無い表。
    #[must_use]
    pub fn new(screen: Screen) -> WindowSurfaces {
        WindowSurfaces { screen, windows: BTreeMap::new(), refresh: Refresh::default(), frames: BTreeMap::new() }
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

    /// 作ったウィンドウ `hwnd` の、まだ描いていない面を足す。子なら `parent` は親。
    pub fn open(&mut self, hwnd: Hwnd, parent: Option<Hwnd>, client: Rect<i32>, reach: Reach) {
        self.windows.insert(hwnd, WindowSurface { client, parent, reach, canvas: Shown::default(), drawn: false, seen: None, written: Vec::new() });
    }

    /// 壊したウィンドウ `hwnd` の面を捨てる。
    pub fn close(&mut self, hwnd: Hwnd) {
        self.windows.remove(&hwnd);
        self.frames.remove(&hwnd);
    }

    /// ウィンドウ `hwnd` のクライアントを `client` へ移した。描いてある画素は左上をそろえて残し、様式の書き換えで隠したウィンドウの前に得た
    /// DC の描ける範囲は空にする。
    ///
    /// # 契約
    /// - 後: 場所が `client` で、大きさが変わっていれば画素を並べ直した ([`Shown::reflow`])。無いウィンドウでは何も変えない @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
    /// - 変える: self.windows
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
    /// - 変える: self.windows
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
    /// - 変える: self.windows
    pub fn place_frame(&mut self, hwnd: Hwnd, window: Rect<i32>) {
        let Some(layer) = self.frames.get_mut(&hwnd) else { return };
        layer.place(window);
    }

    /// ウィンドウ `hwnd` が見えるかを `reach` にする。
    ///
    /// # 契約
    /// - 後: 見えるかは `reach`。無いウィンドウでは何も変えない @test(sake::guests restyle::the_default_host_matches_windows)
    /// - 変える: self.windows
    pub fn show(&mut self, hwnd: Hwnd, reach: Reach) {
        if let Some(window) = self.windows.get_mut(&hwnd) {
            window.reach = reach;
        }
    }

    /// ウィンドウ `hwnd` のクライアントのうち描ける所を `seen` にする (`None` なら狭めない)。
    ///
    /// # 契約
    /// - 後: 描ける所は `seen`。無いウィンドウでは何も変えない @test(sake::guests dcclip::the_default_host_matches_windows)
    /// - 変える: self.windows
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
    /// - 変える: self.windows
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
        Some((root, Some(Shared::within(parent, child))))
    }

    /// ウィンドウ `hwnd` の DC で描けるか: 自分と親から上の全てが見えるか、様式の書き換えで隠した前からの DC か。
    fn drawable(&self, hwnd: Hwnd) -> bool {
        if self.keeps_dc(hwnd) {
            return true;
        }
        let mut next = Some(hwnd);
        while let Some(at) = next {
            match self.windows.get(&at) {
                Some(window) if window.reach == Reach::Shown => next = window.parent,
                _ => return false,
            }
        }
        true
    }

    /// DC のウィンドウ `hwnd` の、今描ける面の並び。
    ///
    /// 見えないウィンドウ、クライアントの大きさが 0 のウィンドウ、壊した後も残るクラスの DC の指すウィンドウは、描けるところの無い
    /// [`Layout::EMPTY`] (Windows 実機 guest/classdc.golden: 隠れたウィンドウの DC の GetClipBox は NULLREGION と空の矩形)。
    /// 様式の書き換えで隠した直後だけは、前に得た DC でまだ描ける (guest/restyle.golden)。
    ///
    /// # 契約
    /// - 後: 見えるウィンドウと、様式の書き換えで隠して DC の範囲を作り直していないウィンドウの、クライアントの面の並び。他は空の並び @test(sake::gui gui::the_gui_scenario_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
    #[must_use]
    pub fn layout(&self, pane: Pane) -> Layout {
        self.rect(pane).filter(|_| self.drawable(pane.window())).and_then(layout_of).absent(Absent::NotFound, Layout::EMPTY)
    }

    /// ウィンドウ `window` のクライアント域の大きさ。見えていないウィンドウでも答える。
    ///
    /// # 契約
    /// - 拒む: 面の無いウィンドウか、大きさが 0 なら `None`
    /// - 後: クライアント域の幅と高さ @test(sake::guests gdipvis::the_default_host_matches_windows)
    #[must_use]
    pub fn client_extent(&self, window: Hwnd) -> Option<Size<u32>> {
        let layout = self.rect(Pane::Client(window)).and_then(layout_of)?;
        Some(Size { width: layout.width(), height: layout.height() })
    }

    /// 部分 `pane` の画面の座標の長方形。
    fn rect(&self, pane: Pane) -> Option<Rect<i32>> {
        let surface = self.windows.get(&pane.window())?;
        match pane {
            Pane::Client(_) => Some(surface.client),
            Pane::Whole(hwnd) => self.frames.get(&hwnd).map(|layer| layer.rect),
        }
    }

    /// DC のウィンドウ `hwnd` の、今描ける範囲 (クライアントの座標): 面 ([`WindowSurfaces::layout`]) のうち画面に入る所。ウィンドウの DC は
    /// 画面からはみ出さない (Windows 実機 guest/fulldraw.golden の dc)。
    ///
    /// # 契約
    /// - 後: 面の全体と画面の重なり @test(sake::guests fulldraw::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
    #[must_use]
    pub fn area(&self, pane: Pane) -> Area {
        let bounds = self.layout(pane).bounds();
        self.screen_area(pane).map(|screen| bounds.intersect(screen)).absent(Absent::NotFound, bounds)
    }

    /// 画面の全体を、ウィンドウ `hwnd` のクライアントの座標にしたもの。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None`
    /// - 後: 左上がクライアントの左上の負、大きさが画面の大きさの矩形 @test(sake::guests fulldraw::the_default_host_matches_windows)
    #[must_use]
    fn screen_area(&self, pane: Pane) -> Option<Area> {
        let (left, top) = self.origin(pane)?;
        let (width, height) = self.screen.size();
        Some(Area::at(Point { x: 0i64.saturating_sub(i64::from(left)), y: 0i64.saturating_sub(i64::from(top)) }, Size { width: i64::from(width), height: i64::from(height) }))
    }

    /// 領域 `region` (ウィンドウ `hwnd` のクライアントの座標) の、画面に入る所。ウィンドウの DC も BeginPaint の更新の矩形も画面から
    /// はみ出さない (Windows 実機 guest/fulldraw.golden の dc・paint)。
    ///
    /// # 契約
    /// - 後: `region` と、画面をクライアントの座標にしたものの重なり。無いウィンドウは `region` のまま @test(sake::guests fulldraw::the_default_host_matches_windows)
    #[must_use]
    pub fn on_screen(&self, hwnd: Hwnd, region: &Region) -> Region {
        self.screen_area(Pane::Client(hwnd)).map(|screen| region.intersect(screen)).absent_with(Absent::NotFound, || region.clone())
    }

    /// 部分 `pane` の左上の画面の座標。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None`
    /// - 後: 部分の左上の (x, y) @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests windc::the_default_host_matches_windows)
    #[must_use]
    pub fn origin(&self, pane: Pane) -> Option<(i32, i32)> {
        self.rect(pane).map(|rect| (rect.left, rect.top))
    }

    /// ウィンドウ `hwnd` のクライアントの画素のうち、バイトの範囲 `range` の写し (子の写しの全体を作らない)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: クライアントの画素 (上から下への 32 ビットの行) のその範囲。子はいちばん上の親の面の中の画素、面の外と、まだ描いていない面は 0 @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees) @test(a_hung_drawing_is_painted_when_read)
    /// - 変える: self.windows
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 範囲はどの値でも (外は 0)
    #[flux_rs::spec(fn(&mut Self, Pane, core::ops::Range<usize>) -> Option<Vec<u8>>)]
    pub fn pixels_in(&mut self, pane: Pane, range: core::ops::Range<usize>) -> Option<Vec<u8>> {
        let hwnd = match pane {
            Pane::Client(hwnd) => hwnd,
            Pane::Whole(hwnd) => {
                let window = self.windows.get_mut(&hwnd)?;
                let (client, layer) = (window.client, self.frames.get(&hwnd)?);
                return Some(window.canvas.lend(|canvas| layer.read(client, canvas, range)));
            }
        };
        let (root, shared) = self.shared(hwnd)?;
        Some(self.windows.get_mut(&root)?.canvas.lend(|pixels| match shared {
            Some(shared) => shared.lift(pixels, range),
            None => painted(pixels, range),
        }))
    }

    /// ウィンドウ `hwnd` の面を `shown` にして、描いた印を付ける。子のウィンドウでなければ、画素は読むときまで塗らない。
    ///
    /// # 契約
    /// - 前: `shown` はクライアントの大きさで、四つ目のバイトは 0 @caller
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: 面の画素は `shown` の画素。子はいちばん上の親の面の中の自分の所だけ @test(a_hung_drawing_is_painted_when_read) @test(sake::guests d3d9state::the_default_host_matches_windows)
    /// - 変える: self.windows
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd, Shown) -> Option<()>)]
    fn hang(&mut self, hwnd: Hwnd, shown: Shown) -> Option<()> {
        let (root, shared) = self.shared(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        window.drawn = true;
        match shared {
            Some(shared) => window.canvas.lend(|canvas| shared.lower(canvas, &shown.into_pixels())),
            None => window.canvas = shown,
        }
        Some(())
    }

    /// 大きさ `width` × `height` の画面の画素 (青・緑・赤・0 の並び、上の行から)。`front_first` は重なりの上から並べたウィンドウ。
    ///
    /// # 契約
    /// - 後: 見えるウィンドウのクライアントを Z 順の奥から重ねた画素。他は 0 @test(sake::guests d3d8cursor::the_default_host_matches_windows)
    /// - 変える: self.windows
    ///
    /// 篩型で絞らない: 大きさはどの値でも (画素を並べるだけ)
    #[flux_rs::spec(fn(&mut Self, (u32, u32), &[Hwnd]) -> Vec<u8>)]
    pub fn screen_pixels(&mut self, (width, height): (u32, u32), front_first: &[Hwnd]) -> Vec<u8> {
        let mut screen = vec![0; Shared::len((width, height))];
        let whole = Rect { left: 0, top: 0, right: width.cast_signed(), bottom: height.cast_signed() };
        for hwnd in front_first.iter().rev() {
            let Some(window) = self.windows.get_mut(hwnd).filter(|window| window.reach == Reach::Shown) else { continue };
            let client = window.client;
            let Some(seen) = whole.overlap(client) else { continue };
            let row = |across: i32, y: i32, x: i32| sake::guest::host_len(y.unsigned_abs().saturating_mul(across.unsigned_abs()).saturating_add(x.unsigned_abs()).saturating_mul(4));
            let len = row(0, 0, seen.right.saturating_sub(seen.left));
            let across = client.right.saturating_sub(client.left);
            window.canvas.lend(|pixels| {
                for y in seen.top..seen.bottom {
                    let from = row(across, y.saturating_sub(client.top), seen.left.saturating_sub(client.left));
                    let to = row(whole.right, y, seen.left);
                    if let (Some(to), Some(line)) = (screen.get_mut(to..to.saturating_add(len)), pixels.get(from..from.saturating_add(len))) {
                        to.copy_from_slice(line);
                    }
                }
            });
        }
        screen
    }

    /// ウィンドウ `hwnd` のクライアントの面を `draw` で書き、書けたら描いた印を付ける。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`、`draw` が拒めばその誤り
    /// - 後: `draw` の書いた画素に描いた印を付けた。子はいちばん上の親の面の中の写しに書いて戻す @test(sake::guests ctlpaint::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    /// - 失敗: 変えうる self.windows — 面を伸ばした後か、`draw` が書く途中で止まる
    /// - 順序: 面を伸ばしてから書き、描いた印を付ける
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn<E, F>(&mut Self, Hwnd, F) -> Option<Result<(), E>>)]
    pub fn draw<E, F: FnOnce(&mut Vec<u8>) -> Result<(), E>>(&mut self, hwnd: Hwnd, draw: F) -> Option<Result<(), E>> {
        let (root, shared) = self.shared(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        let size = window.client.size();
        let drawn = window.canvas.lend(|canvas| {
            canvas.resize(Shared::len(size), 0);
            let Some(shared) = shared else { return draw(canvas) };
            let mut pixels = shared.lift(canvas, 0..Shared::len(shared.size()));
            let drawn = draw(&mut pixels);
            if drawn.is_ok() {
                shared.lower(canvas, &pixels);
            }
            drawn
        });
        window.drawn |= drawn.is_ok();
        Some(drawn)
    }

    /// `pane` の画素のバイトの範囲 `start..` に `bytes` を書き、描いた印を付ける。ウィンドウか先祖が無いか、範囲が面の外
    /// なら `None`。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無いか、範囲が面の外なら `None`
    /// - 後: 範囲の画素は `bytes`。ウィンドウの全体ではクライアントの所はクライアントの面、他は枠の層に書く。手間は `bytes` の長さに比例する (ウィンドウの全体を作らない) @test(a_range_of_the_whole_window_changes_only_itself) @test(sake::windc a_drawing_on_the_frame_reaches_the_host)
    /// - 変える: self.windows, self.frames
    ///
    /// 篩型で絞らない: 範囲はどの値でも (外は `None`)
    #[flux_rs::spec(fn(&mut Self, Pane, usize, &[u8]) -> Option<()>)]
    pub fn write(&mut self, pane: Pane, start: usize, bytes: &[u8]) -> Option<()> {
        match pane {
            Pane::Client(hwnd) => {
                let range = start..start.checked_add(bytes.len())?;
                let written = self.draw(hwnd, |canvas| canvas.get_mut(range).map(|to| to.copy_from_slice(bytes)).ok_or(()))?;
                written.ok()
            }
            Pane::Whole(hwnd) => {
                let window = self.windows.get_mut(&hwnd)?;
                let (client, layer) = (window.client, self.frames.get_mut(&hwnd)?);
                window.canvas.lend(|canvas| {
                    canvas.resize(Shared::len(client.size()), 0);
                    layer.write(client, canvas, start, bytes)
                })?;
                window.drawn = true;
                Some(())
            }
        }
    }

    /// ウィンドウ `hwnd` のクライアントの全ての画素を、面の行ごとに `draw` に直に書かせ、描いた印を付ける。前の画素を読まない絵
    /// (動画の一枚) のためで、子の写しを作って戻す [`WindowSurfaces::draw`] より速い。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか先祖が無ければ `None`
    /// - 後: 面の中に見えるクライアントの行ごとに、上から順に、クライアントの中の行・初めの列と、その画素の並びで `draw` を呼び、描いた印を付けた @test(sake::guests mcivideo::the_default_host_matches_windows) @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    /// - 順序: 書いてから描いた印を付ける
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn<F>(&mut Self, Hwnd, F) -> Option<()>)]
    pub fn cover<F: FnMut(usize, usize, &mut [u8])>(&mut self, hwnd: Hwnd, draw: F) -> Option<()> {
        let (root, shared) = self.shared(hwnd)?;
        let window = self.windows.get_mut(&root)?;
        let shared = shared.absent_with(Absent::Declined, || Shared::whole(window.client.size()));
        window.canvas.lend(|canvas| shared.rows(canvas, draw));
        window.drawn = true;
        Some(())
    }

    /// ウィンドウ `hwnd` の面に描いた画素があれば、場所か大きさが変わったので同じ画素をもう一度見せる印を付ける。
    ///
    /// # 契約
    /// - 後: 面が空でなければ描いた印が付く。空の面とウィンドウの無い番号では何も変えない @test(sake::guests formmove::the_default_host_matches_windows) @test(a_moved_form_is_shown_again)
    /// - 変える: self.windows
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub fn redraw_same(&mut self, hwnd: Hwnd) {
        if let Some(window) = self.windows.get_mut(&hwnd) {
            window.drawn |= window.canvas.is_drawn();
            let Some(layer) = self.frames.get_mut(&hwnd) else { return };
            layer.show_again();
            window.drawn = true;
        }
    }

    /// いちばん上の親 `root` の面を前に見せてから描いていれば、その画素を渡して描いた印を消す。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、前に見せてから描いていなければ `None`
    /// - 後: 面の画素か見せた面の写し。描いた印は無い @test(a_child_draws_on_the_surface_the_host_sees)
    /// - 変える: self.windows
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd) -> Option<Shown>)]
    fn take_drawn(&mut self, root: Hwnd) -> Option<Shown> {
        let window = self.windows.get_mut(&root)?;
        core::mem::take(&mut window.drawn).then(|| window.canvas.clone())
    }

    /// 前に見せてから描いた面を持つウィンドウ (番号の順)。
    fn unshown(&self) -> impl Iterator<Item = Hwnd> {
        self.windows.iter().filter_map(|(&hwnd, window)| window.drawn.then_some(hwnd))
    }

    /// 描いたウィンドウの面をホストへ見せる (前に見せてから描いていなければ何もしない)。子はいちばん上の親の面を見せる。
    ///
    /// # 契約
    /// - 後: 前に見せてから描いていれば、ウィンドウの面の画面をホストへの出力に足し (様式の書き換えで隠したウィンドウなら足さず)、描いた印を消す。描いていなければ何もしない @test(the_gui_scenario_matches_windows)
    /// - 変える: self.windows, env
    pub fn present(&mut self, env: &mut Env<'_>, hwnd: Hwnd) {
        let Some(root) = self.root(hwnd) else { return };
        let Some(shown) = self.take_drawn(root) else { return };
        if self.style_hidden(root) {
            return;
        }
        let Some(client) = self.windows.get(&root).map(|window| window.client) else { return };
        if let Some(layout) = layout_of(client) {
            let shown = shown.sized(sake::guest::host_len(layout.bytes()));
            env.outputs.push(Output::Frame(Frame { window: root.0, left: client.left, top: client.top, width: layout.width(), height: layout.height(), at: env.kernel.now(), shown }));
        }
        if let Some(layer) = self.frames.get_mut(&root) {
            let (rect, shown) = (layer.rect, layer.take_unshown());
            if let (Some(pixels), (width, height)) = (shown, rect.size()) {
                env.outputs.push(Output::Border(Box::new(Border { window: root.0, left: rect.left, top: rect.top, width, height, at: env.kernel.now(), shown: Shown::Pixels(pixels) })));
            }
        }
    }

    /// 画素のある全てのウィンドウの面を、もう一度ホストへ見せる。
    ///
    /// # 契約
    /// - 後: 画素のある面を、番号の順にホストへの出力に足した。描いた印は変えない (まだ見せていない面は、見せるはずだった時にも見せる) @test(sake::saves the_screen_and_the_sounds_come_back)
    /// - 変える: self.windows, env
    pub fn present_all(&mut self, env: &mut Env<'_>) {
        let windows: Vec<Hwnd> = self.windows.keys().copied().collect();
        for hwnd in windows {
            let unshown = self.windows.get(&hwnd).is_some_and(|window| window.drawn);
            let border = self.frames.get(&hwnd).is_some_and(FrameLayer::unshown);
            self.redraw_same(hwnd);
            self.present(env, hwnd);
            if let Some(window) = self.windows.get_mut(&hwnd) {
                window.drawn = unshown;
            }
            if let Some(layer) = self.frames.get_mut(&hwnd) {
                layer.mark(border);
            }
        }
    }

    /// 他の DLL の面 (DirectDraw の主面) を写すために、ウィンドウの面を `draw` で書き換えてホストへ見せる。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、`draw` が拒めば `End`
    /// - 後: `draw` が書いたウィンドウの面をホストへの出力に足した @test(sake::guests ddclip::the_default_host_matches_windows)
    /// - 変える: self.windows, env
    /// - 失敗: 変えうる self.windows — `draw` が書く途中で止まる
    /// - 順序: 書いてから描いた印を付け、最後にホストへ見せる
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn<F>(&mut Self, &mut Env, Hwnd, F) -> Result<(), End>)]
    pub fn draw_over<F: FnOnce(&mut Vec<u8>) -> Result<(), End>>(&mut self, env: &mut Env<'_>, hwnd: Hwnd, draw: F) -> Result<(), End> {
        self.draw(hwnd, draw).ok_or(state("面を写すウィンドウが無い"))??;
        self.present(env, hwnd);
        Ok(())
    }

    /// ウィンドウ `hwnd` の面を、塗っていないかもしれない面 `shown` にしてホストへ見せる (Direct3D の Present)。
    ///
    /// # 契約
    /// - 前: `shown` はクライアントの大きさで、四つ目のバイトは 0 @caller
    /// - 拒む: ウィンドウが無ければ `End`
    /// - 後: 面を `shown` にし、ホストへの出力に足した @test(sake::guests d3d9state::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
    /// - 変える: self.windows, env
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Hwnd, Shown) -> Result<(), End>)]
    pub fn hang_over(&mut self, env: &mut Env<'_>, hwnd: Hwnd, shown: Shown) -> Result<(), End> {
        self.hang(hwnd, shown).ok_or(state("面を写すウィンドウが無い"))?;
        self.present(env, hwnd);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
