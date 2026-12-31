//! DC の状態と、DC が選ぶもの。

mod bitmap;
mod dc;
mod font;
mod spare;

pub use bitmap::{Artwork, Bitmap, Device, Dib, Format};
pub use dc::Dc;
pub use font::{ChosenFont, Trace};
pub use spare::Spare;

use sake_raster::gdi::region::{Mode, combine_scanline};
use sake_raster::gdi::figure::Spot;
use sake_raster::geom::Point;
use sake_raster::gdi::path::Bracket;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::dash::ChosenPen;
use crate::dc::{Attributes, Hgdi};
use crate::placement::Placement;
use crate::surface::{Held, Region};

/// DC が描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Surface {
    /// メモリ DC が選んでいるビットマップ。
    Bitmap(Hgdi),
    /// ウィンドウのクライアント (GetDC・BeginPaint・WM_ERASEBKGND の DC)。
    Window(Hwnd),
    /// 枠を含むウィンドウの全体 (GetWindowDC の DC)。
    Frame(Hwnd),
    /// 画面 (GetDC(NULL) の DC)。
    Screen,
}

/// SaveDC が保存する DC の状態。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct DcState {
    /// 描く先。
    surface: Surface,
    /// 選んでいるブラシ。
    pub brush: Hgdi,
    /// 論理の座標から装置の座標への写像と、ペンの位置。
    place: Placement,
    /// アプリの clip の領域 (装置の座標)。無ければ面の全体。
    pub clip: Option<Held>,
    /// meta 領域 (装置の座標。`SetMetaRgn` が clip を重ねたもの)。無ければ面の全体。
    pub meta: Option<Held>,
    /// システムの領域 (ウィンドウの DC の描ける範囲。BeginPaint なら更新の領域)。メモリ DC は `None`。
    pub system: Option<Region>,
    /// 選んでいる論理パレット (作ったときは DEFAULT_PALETTE)。
    pub palette: Hgdi,
    /// 選んでいるペン (作ったときは BLACK_PEN)。
    pub pen: ChosenPen<Hgdi>,
    /// パス: BeginPath からの記録か、EndPath のできたもの (guest/gdipath.golden)。
    pub path: Bracket,
    /// 背景の色と形、文字の色、ブラシの原点。
    pub attributes: Attributes,
    /// 選んでいるフォント (作ったときは SYSTEM_FONT)。
    pub font: ChosenFont,
    /// ウィンドウの描ける所の変化を追うか。
    pub narrowing: Narrowing,
}

/// ウィンドウの DC の描ける範囲が、後から変わる子のウィンドウを追うか (Windows 実機 guest/dcclip.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Narrowing {
    /// [`DcState::system`] だけで決まる (非クライアントを描く DC、メモリ DC)。
    Fixed,
    /// 描くときの、ウィンドウの描ける所 ([`crate::windowed::WindowSurfaces::seen`]) でさらに狭める (クライアントを描く DC)。
    Follows,
}

/// 導いた `Clone` (組の欄 `(i32, i32)` の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for DcState {
    fn clone(&self) -> DcState {
        DcState { surface: self.surface, brush: self.brush, place: self.place, clip: self.clip.clone(), meta: self.meta.clone(), system: self.system.clone(), palette: self.palette, pen: self.pen, path: self.path.clone(), attributes: self.attributes, font: self.font, narrowing: self.narrowing }
    }
}

impl DcState {
    /// 写像と位置。
    #[must_use]
    pub const fn place(&self) -> &Placement {
        &self.place
    }

    /// 写像を `change` で変える。
    ///
    /// # 契約
    /// - 後: 写し方が変われば、記録の途中のパスの次の線は新しい輪郭を始める @test(sake::guests gdipath::the_default_host_matches_windows)
    pub fn remap<T>(&mut self, change: impl FnOnce(&mut sake_raster::gdi::map::Mapping) -> T) -> T {
        let (answer, turned) = self.place.remap(change);
        if turned {
            self.path.lift();
        }
        answer
    }

    /// 領域とパスを除いた現在の状態。描画の間に持つ写しでは、clip は描画先の `Target` が重ねたものを持つ。
    ///
    /// # 契約
    /// - 後: 領域とパスの他は同じで、アプリとシステムの clip もパスも無い @test(the_gdi_scenario_matches_windows)
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn bare(&self) -> Self {
        DcState { surface: self.surface, brush: self.brush, place: self.place, clip: None, meta: None, system: None, palette: self.palette, pen: self.pen, path: Bracket::None, attributes: self.attributes, font: self.font, narrowing: self.narrowing }
    }

    /// プログラムが選んでいる領域: meta 領域と clip の重なり。どちらも無ければ `None` (`GetRandomRgn` の 3)。
    ///
    /// # 契約
    /// - 後: 片方だけならそれ、両方なら重なり @test(crate::clipping::tests::a_selected_region_is_inside_both)
    #[must_use]
    pub fn selected(&self) -> Option<Region> {
        match (&self.meta, &self.clip) {
            (Some(meta), Some(clip)) => Some(combine_scanline(meta.points().areas(), clip.points().areas(), Mode::And)),
            (Some(only), None) | (None, Some(only)) => Some(only.points().clone()),
            (None, None) => None,
        }
    }

    /// メモリ DC が選んでいるビットマップ。ウィンドウの DC なら `None`。
    ///
    /// # 契約
    /// - 拒む: ウィンドウの DC なら `None`
    /// - 後: メモリ DC が選んでいるビットマップ @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn bitmap(&self) -> Option<Hgdi> {
        match self.surface {
            Surface::Bitmap(bitmap) => Some(bitmap),
            Surface::Window(_) | Surface::Frame(_) | Surface::Screen => None,
        }
    }

    /// 子のウィンドウの DC が、親 `into` の面へ描くときの状態: [`DcState::bare`] の、装置の座標を `by` (親のクライアントの中の子の
    /// 左上) だけずらし、描く先を親にしたもの。描ける範囲は呼び出し元が子の座標で決めてずらす。
    ///
    /// # 契約
    /// - 後: 描く先は `into`、写像・弧の終わりの位置・模様を並べる原点は `by` だけ進む @test(a_displaced_state_draws_on_the_lender)
    #[must_use]
    pub fn lent(&self, into: Hwnd, by: Point<i32>) -> Self {
        let mut state = self.bare();
        state.surface = Surface::Window(into);
        state.narrowing = Narrowing::Fixed;
        state.place = state.place.displaced(by);
        state.attributes.displace_brush([by.x, by.y]);
        state
    }

    /// 作ったばかりの DC の状態。
    #[must_use]
    pub fn new(made: Made) -> Self {
        let Made { surface, brush, palette, pen, attributes, font, system } = made;
        DcState { surface, brush, place: Placement::INITIAL, clip: None, meta: None, system, palette, pen, path: Bracket::None, attributes, font, narrowing: Narrowing::Fixed }
    }

    /// 描く先。
    #[must_use]
    pub const fn surface(&self) -> Surface {
        self.surface
    }

    /// ビットマップ `bitmap` を描く先にする。
    pub const fn draw_on(&mut self, bitmap: Hgdi) {
        self.surface = Surface::Bitmap(bitmap);
    }

    /// ウィンドウ `hwnd` のクライアントを描く先にする。
    pub const fn aim_at(&mut self, hwnd: Hwnd) {
        self.surface = Surface::Window(hwnd);
    }

    /// ペンの位置を `position` (論理の座標) にする。
    pub const fn reach(&mut self, position: [i32; 2]) {
        self.place.reach(position);
    }

    /// 閉じて終えた `PolyDraw` の位置へ移す ([`crate::placement::Placement::close_at`])。
    pub const fn close_at(&mut self, logical: [i32; 2], at: sake_raster::gdi::figure::Spot) {
        self.place.close_at(logical, at);
    }

    /// 弧の終わりの装置の点 `at` へ位置を移す。
    pub const fn land(&mut self, at: Spot) {
        self.place.land(at);
    }

    /// 現在の位置を求めたと覚える。
    pub fn ask_position(&mut self) -> [i32; 2] {
        self.place.ask()
    }
}

/// 作る DC が初めに持つもの。
pub struct Made {
    /// 描く先。
    pub surface: Surface,
    /// 選んでいるブラシ。
    pub brush: Hgdi,
    /// 選んでいる論理パレット。
    pub palette: Hgdi,
    /// 選んでいるペン。
    pub pen: ChosenPen<Hgdi>,
    /// 背景の色と形など。
    pub attributes: Attributes,
    /// 選んでいるフォント。
    pub font: ChosenFont,
    /// システムの領域。
    pub system: Option<Region>,
}
