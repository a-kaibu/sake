//! GDI: メモリ DC、DIB セクション、ブラシ。関数は [`api`]、画素の規則は [`surface`]。
//!
//! DIB の画素はゲストのメモリにあり、GDI の関数は呼ぶたびにそのメモリを読んで書く。だから
//! ゲストが直に書いた内容は、GdiFlush の有無に関わらず次の GDI の関数から見える (Windows も
//! DIB セクションへの描画を GdiFlush までに必ず終える)。

#[cfg(flux)]
extern crate flux_core;

pub mod cases;
pub use sake_gdi32_core::colorref;
pub mod api;
mod brushorigin;
pub mod buffer;
mod charset;
mod colorspace;
mod dc;
pub mod artwork;
mod dcattr;
mod deletion;
mod family;
pub mod display;

pub mod drawnbuffer;
pub mod attrs;
pub mod device;
mod entry;
pub mod control;
pub mod draw;
pub use self::draw::{ClassBrush, erase_background};
mod making;
pub mod metafile;
pub mod object;
pub use sake_gdi32_core::packed;
pub mod palette;
pub mod path;
pub mod pen;
mod pixelformat;
pub mod regions;
pub(crate) mod mapping;
mod spare;
pub use self::spare::Spare;
pub use sake_gdi32_core::surface;
mod syspalette;
mod tile;
pub mod text;
pub mod look;
mod needs;
mod then;
pub use then::{LEAF, next_shape};
pub mod progress;
pub mod sprite;
pub mod windowed;

pub use self::draw::{draw_focus_rect, fill_rect, frame_rect, invert_rect};
pub use self::draw::draw_bitmap;

use sake_save::Save;
use crate::colorref::ColorRef;
use sake_ordered::{BTreeMap, BTreeSet};

use kome::ThreadId;

use sake::guest::Va;
use sake::win::args::{FromArg, Hwnd};
use sake::win::api::Dll;
use sake::win::ctx::{Borrowed, DllState, Holds, Within};
use sake::end::End;
use sake::run::{CodePage, FontList, MachineFont, Options};
use sake::win::gui::{Beneath, Gui, machine_fonts};
use sake::win::leaf::Loans;
use sake::win::{Core, Windows};
use self::brushorigin::BrushOrigin;
use self::text::font::Font;
use self::family::{Family, Handles};
pub use self::pen::Life;
use self::text::smooth::ChosenFont;
use sake_gdi32_core::dash;
use sake_gdi32_core::placement::Placement;

/// DC に選んだペンと破線の位相。
pub type ChosenPen = dash::ChosenPen<Hgdi>;
use self::path::MiterLimit;
use sake_raster::gdi::path::Bracket;
use self::pen::Pen;
use self::surface::{Held, Layout, Quad, Region};

include!(concat!(env!("OUT_DIR"), "/stock_table.rs"));
include!(concat!(env!("OUT_DIR"), "/stock_japanese_table.rs"));

/// GDI のオブジェクトのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Hgdi(pub u32);

impl FromArg for Hgdi {
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    fn from_arg(raw: u32) -> Self {
        Hgdi(raw)
    }
}

/// 標準のオブジェクトのハンドルの基 (GetStockObject の番号 i は基 + 4 (i + 1))。
const STOCK_BASE: u32 = 0x0090_0000;
/// システムの色のブラシのハンドルの基 (色の番号 i は基 + 4 i)。
const SYSTEM_BRUSH_BASE: u32 = 0x0091_0000;
/// 作ったオブジェクトの最初のハンドル。
const FIRST_HANDLE: u32 = 0x0100_0000;
/// 標準のオブジェクトの最後の番号 (DEFAULT_BITMAP)。
const LAST_STOCK: u32 = 21;
/// WHITE_BRUSH の番号 (DC の作成時に選ばれているブラシ)。
const WHITE_BRUSH: u32 = 0;
/// BLACK_PEN の番号 (DC の作成時に選ばれているペン)。
const BLACK_PEN: u32 = 7;
/// DC の作成時に選ばれている 1×1 の白黒ビットマップの番号 (DEFAULT_BITMAP)。
const DEFAULT_BITMAP: u32 = 21;
/// DC の作成時に選ばれている標準のパレットの番号 (DEFAULT_PALETTE)。
const DEFAULT_PALETTE: u32 = 15;
/// DC の作成時に選ばれているフォントの番号 (SYSTEM_FONT。メモリ DC と画面の DC、guest/fontselect.golden)。
const SYSTEM_FONT: u32 = 13;

/// ブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Brush {
    /// 一色。
    #[save(1)]
    Solid(#[save(1)] ColorRef),
    /// 何も塗らない (NULL_BRUSH)。
    #[save(2)]
    Hollow,
    /// 網かけ (CreateHatchBrush)。形は 0..=5 (HS_HORIZONTAL..HS_DIAGCROSS)。
    #[save(3)]
    Hatch(#[save(1)] ColorRef, #[save(2)] u32),
    /// ビットマップの模様 (CreatePatternBrush など)。模様はこのハンドルで引く ([`tile`])。
    #[save(4)]
    Tile(#[save(1)] Hgdi),
}

/// DIB セクション。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Dib {
    /// 画素のメモリ (ゲストの中)。
    #[save(1)]
    pub bits: Va,
    /// 確保したメモリの長さ (ページの倍数)。
    #[save(2)]
    pub mapped: u32,
    /// 大きさと並び。
    #[save(3)]
    pub layout: Layout,
    /// 色表 (8 ビットのとき)。
    #[save(4)]
    pub palette: Vec<Quad>,
}

/// 他の DLL の面の画素を描く先にする、貸したメモリ DC ([`Gdi::lend`])。写せないので、返せるのは一度だけ。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Lent {
    /// DC。
    #[save(1)]
    dc: Hgdi,
    /// 初めに選んだ、面の画素のビットマップ。
    #[save(2)]
    bitmap: Hgdi,
}

impl Lent {
    /// ゲストへ渡すハンドル。
    ///
    /// # 契約
    /// - 後: 貸した DC のハンドル @test(sake::guests dddc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (返すだけ)
    #[must_use]
    pub const fn handle(&self) -> u32 {
        self.dc.0
    }
}

/// ビットマップ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Bitmap {
    /// DC の作成時に選ばれている 1×1 の白黒ビットマップ。
    #[save(1)]
    Default,
    /// DIB セクション。
    #[save(2)]
    Dib(#[save(1)] Dib),
    /// 装置のビットマップ (CreateCompatibleBitmap)。画素は sake の中に持つ。
    #[save(3)]
    Device(#[save(1)] Device),
    /// Windows の絵 (システムのカーソル) の色の面の写し。絵は Windows のもので、大きさだけを持つ。
    /// 画素に触れる関数は、この形を必ず見分けて止まる。
    #[save(4)]
    Artwork(#[save(1)] artwork::Artwork),
}

impl Bitmap {
    /// 幅と高さ (画素)。
    ///
    /// # 契約
    /// - 後: 既定のビットマップは 1×1、DIB セクションは並びの幅と高さ、装置のビットマップは作った幅と高さ @test(sake::guests dialog::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさは作ったときに確かめた値を写すだけ
    #[must_use]
    pub const fn size(&self) -> (u32, u32) {
        match self {
            Self::Default => (1, 1),
            Self::Dib(dib) => (dib.layout.width(), dib.layout.height()),
            Self::Device(Device { width, height, .. }) | Self::Artwork(artwork::Artwork { width, height }) => (*width, *height),
        }
    }
}

/// 装置のビットマップの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Format {
    /// 画面と同じ 32 ビット (画面かウィンドウの DC から作った)。
    #[save(1)]
    Screen,
    /// 白黒の 1 ビット (既定のビットマップを選んだメモリ DC から作った)。
    #[save(2)]
    Mono,
}

/// 装置のビットマップ: 大きさ、形式、上の行から並べた画素の色。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Device {
    /// 幅。
    #[save(1)]
    pub width: u32,
    /// 高さ。
    #[save(2)]
    pub height: u32,
    /// 形式。
    #[save(3)]
    pub format: Format,
    /// 画素の色 (幅 × 高さ、上の行から)。
    #[save(4)]
    pub pixels: Vec<surface::Rgb>,
    /// 画素の上の 8 ビット。
    #[save(5)]
    pub spare: Spare,
}

/// DC が描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Surface {
    /// メモリ DC が選んでいるビットマップ。
    #[save(1)]
    Bitmap(#[save(1)] Hgdi),
    /// ウィンドウのクライアント (GetDC・BeginPaint・WM_ERASEBKGND の DC)。
    #[save(2)]
    Window(#[save(1)] Hwnd),
    /// 枠を含むウィンドウの全体 (GetWindowDC の DC)。
    #[save(4)]
    Frame(#[save(1)] Hwnd),
    /// 画面 (GetDC(NULL) の DC)。
    #[save(3)]
    Screen,
}

/// SaveDC が保存する DC の状態。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct DcState {
    /// 描く先。
    #[save(1)]
    surface: Surface,
    /// 選んでいるブラシ。
    #[save(2)]
    pub brush: Hgdi,
    /// 論理の座標から装置の座標への写像と、ペンの位置。
    #[save(3)]
    place: Placement,
    /// アプリの clip の領域 (装置の座標)。無ければ面の全体。
    #[save(4)]
    pub clip: Option<Held>,
    /// システムの領域 (ウィンドウの DC の描ける範囲。BeginPaint なら更新の領域)。メモリ DC は `None`。
    #[save(5)]
    pub system: Option<Region>,
    /// 選んでいる論理パレット (作ったときは DEFAULT_PALETTE)。
    #[save(6)]
    pub palette: Hgdi,
    /// 選んでいるペン (作ったときは BLACK_PEN)。
    #[save(7)]
    pub pen: ChosenPen,
    /// パス: BeginPath からの記録か、EndPath のできたもの (guest/gdipath.golden)。
    #[save(8)]
    pub path: Bracket,
    /// 背景の色と形、文字の色、ブラシの原点。
    #[save(9)]
    pub attributes: Attributes,
    /// 選んでいるフォント (作ったときは SYSTEM_FONT)。
    #[save(10)]
    pub font: ChosenFont,
    /// ウィンドウの描ける所の変化を追うか。
    #[save(11, absent = Narrowing::Fixed)]
    pub narrowing: Narrowing,
}

/// ウィンドウの DC の描ける範囲が、後から変わる子のウィンドウを追うか (Windows 実機 guest/dcclip.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Narrowing {
    /// [`DcState::system`] だけで決まる (非クライアントを描く DC、メモリ DC)。
    #[save(1)]
    Fixed,
    /// 描くときの、ウィンドウの描ける所 ([`windowed::WindowSurfaces::seen`]) でさらに狭める (クライアントを描く DC)。
    #[save(2)]
    Follows,
}

/// DC の属性 (guest/dcstate.golden: 作ったときは背景が白で OPAQUE、文字が黒、原点が 0)。値は確かめずに覚える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Attributes {
    /// 背景の色 (SetBkColor の値そのまま)。
    #[save(1)]
    pub background: ColorRef,
    /// 背景の形 (SetBkMode の値そのまま)。
    #[save(2)]
    pub mode: u32,
    /// 文字の色 (SetTextColor の値そのまま)。
    #[save(3)]
    pub text: ColorRef,
    /// ブラシの原点。
    #[save(4)]
    pub brush_origin: BrushOrigin,
    /// 伸縮の形 (SetStretchBltMode の値そのまま。作ったときは BLACKONWHITE = 1)。
    #[save(5)]
    pub stretch: u32,
    /// 多角形の塗りの形 (SetPolyFillMode の値そのまま。作ったときは ALTERNATE = 1)。
    #[save(6)]
    pub polyfill: u32,
    /// ペンの混ぜ方 (SetROP2 の値そのまま。作ったときは R2_COPYPEN = 13)。
    #[save(7)]
    pub rop2: u32,
    /// 文字の揃え (SetTextAlign の値そのまま。作ったときは 0。guest/gditext.golden)。
    #[save(8)]
    pub align: u32,
    /// 文字の間隔 (SetTextCharacterExtra の値そのまま。作ったときは 0。guest/gditext.golden)。
    #[save(9)]
    pub extra: i32,
    /// 円弧の向き (SetArcDirection の 1 か 2。作ったときは反時計回りの 1。guest/gditext.golden)。
    #[save(10)]
    pub arc_direction: u32,
    /// DC_BRUSH の色 (SetDCBrushColor の値そのまま。作ったときは白。guest/dcattr.golden)。
    #[save(11)]
    pub brush_color: ColorRef,
    /// DC_PEN の色 (SetDCPenColor の値そのまま。作ったときは黒。guest/dcattr.golden)。
    #[save(12)]
    pub pen_color: ColorRef,
    /// 向き (SetLayout の値そのまま。作ったときは 0。guest/dcattr.golden)。
    #[save(13)]
    pub layout: u32,
    /// 色の管理の状態 (SetICMMode の 1 か 2 か 4。作ったときは OFF の 1。guest/dcattr.golden)。
    #[save(14)]
    pub icm: u32,
    /// 留め継ぎの長さの限り (guest/gdipath.golden)。
    #[save(15)]
    pub miter: MiterLimit,
    /// 選んでいる色空間 (作ったときは標準の色空間。guest/colorsp.golden)。
    #[save(16)]
    pub color_space: Hgdi,
}

/// OPAQUE。
const OPAQUE: u32 = 2;

/// TRANSPARENT。
const TRANSPARENT: u32 = 1;

impl Attributes {
    /// 作ったときの属性。
    pub const INITIAL: Attributes = Attributes { background: ColorRef::new(0x00FF_FFFF), mode: OPAQUE, text: ColorRef::new(0), brush_origin: BrushOrigin::INITIAL, stretch: 1, polyfill: 1, rop2: 13, align: 0, extra: 0, arc_direction: 1, miter: MiterLimit::INITIAL, brush_color: ColorRef::new(0x00FF_FFFF), pen_color: ColorRef::new(0), layout: 0, icm: dcattr::ICM_OFF, color_space: dcattr::default_color_space() };
}

/// 導いた `Clone` (組の欄 `(i32, i32)` の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for DcState {
    fn clone(&self) -> DcState {
        DcState { surface: self.surface, brush: self.brush, place: self.place, clip: self.clip.clone(), system: self.system.clone(), palette: self.palette, pen: self.pen, path: self.path.clone(), attributes: self.attributes, font: self.font, narrowing: self.narrowing }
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
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn bare(&self) -> Self {
        DcState { surface: self.surface, brush: self.brush, place: self.place, clip: None, system: None, palette: self.palette, pen: self.pen, path: Bracket::None, attributes: self.attributes, font: self.font, narrowing: self.narrowing }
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

}

/// DC。現在の状態に加えて、SaveDC で積んだ状態をその DC 自身が持つ。
///
/// 積み場は DC の状態ではないので、SaveDC の写しには入らない。DC を消せば積み場も
/// そのオブジェクトと一緒に消える。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Dc {
    /// 現在の状態。
    #[save(1)]
    state: DcState,
    /// SaveDC で積んだ状態 (深さは 1 始まりで、積んだ数)。RestoreDC で戻すと、戻した深さとその上は捨てる。
    #[save(2)]
    saved: Vec<DcState>,
}

/// 現在の状態と積み場を写す。読むだけの API は [`Gdi::dc`] で積み場を写さない。
impl Clone for Dc {
    fn clone(&self) -> Dc {
        Dc { state: self.state.clone(), saved: self.saved.clone() }
    }
}

/// 論理パレットを作った方法。8 ビットの面への網かけの段数が変わる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum PaletteOrigin {
    /// 項目を並べて作った (CreatePalette と標準のパレット)。
    #[save(1)]
    Listed,
    /// CreateHalftonePalette で作った中間調のパレット。
    #[save(2)]
    Halftone,
}

/// GDI のオブジェクト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Object {
    /// メモリ DC。
    #[save(1)]
    Dc(#[save(1)] Box<Dc>),
    /// ビットマップ。選ばれている DC があればその DC。
    #[save(2)]
    Bitmap(#[save(1)] Bitmap, #[save(2)] Option<Hgdi>),
    /// ブラシ。
    #[save(3)]
    Brush(#[save(1)] Brush),
    /// 論理パレットの項目 (PALETTEENTRY の 4 バイトをそのまま。peFlags も変えない)。
    #[save(4)]
    Palette(#[save(1)] Vec<u32>, #[save(2, absent = PaletteOrigin::Listed)] PaletteOrigin),
    /// ペン。
    #[save(5)]
    #[save(retired(2))]
    Pen(#[save(1)] Pen),
    /// 論理フォント。消したフォントも GetObjectType は OBJ_FONT のまま残る (guest/fontselect.golden)。
    #[save(6)]
    Font(#[save(1)] Box<Font>, #[save(2)] Life),
    /// 論理的な色空間 (標準のオブジェクトの番号 20 と CreateColorSpaceA・CreateColorSpaceW)。
    #[save(7)]
    ColorSpace(#[save(1)] colorspace::ColorSpace, #[save(2)] Life),
    /// 領域。常に正規の形 (走査線の分解) で持つ。
    #[save(8)]
    Region(#[save(1)] Held),
    /// 開いているメタファイルの DC。
    #[save(9)]
    MetaDc(#[save(1)] Box<metafile::Recording>),
    /// 閉じたメタファイル。
    #[save(10)]
    Metafile(#[save(1)] metafile::Metafile),
}

/// GDI の全てのオブジェクト。
#[derive(Debug, Save)]
pub struct Gdi {
    #[save(1)]
    objects: BTreeMap<Hgdi, Object>,
    #[save(2)]
    handles: Handles,
    /// スレッドごとの途中の書体の列挙 (EnumFontFamiliesExA、呼び戻しの中の列挙は後ろに積む)。
    #[save(3)]
    pub(crate) fonts_walking: BTreeMap<ThreadId, Vec<text::fontlist::FontWalk>>,
    /// DeleteDC で消したメモリ DC のハンドル (ハンドルは使い回さない。SelectObject は ERROR_INVALID_PARAMETER で断る)。
    #[save(4)]
    dead_dcs: BTreeSet<Hgdi>,
    /// DC に選んだまま消したペン・ブラシ・ビットマップ。選んでいる DC が無くなると消える ([`Gdi::bury`]・[`Gdi::orphans`])。
    #[save(20, absent = BTreeSet::new())]
    doomed: BTreeSet<Hgdi>,
    /// ビットマップ (裏の画面) に GDI で描いた文字の覚え ([`draw::texts`])。
    #[save(21, absent = BTreeMap::new())]
    memory_texts: BTreeMap<Hgdi, Vec<windowed::written::Written>>,
    /// CreateDCA で作った表示の装置の DC の段階 (消した後も覚える)。
    #[save(5)]
    displays: BTreeMap<Hgdi, display::Display>,
    /// AddFontMemResourceEx・AddFontResourceEx で登録したフォント (登録の順)。同じフォントを重ねて登録できる (登録の数だけ外す)。
    #[save(6)]
    pub(crate) memfonts: Vec<text::font::Registered>,
    /// 登録の番号の次の値 (1 始まりで減らない。メモリのフォントはこれをハンドルにする)。
    #[save(7)]
    pub(crate) next_memfont: u32,
    /// 読み込み中のファイルのフォントの登録 (要求の番号ごと、[`sake::win::leaf::Reads`])。
    #[save(8)]
    pub(crate) font_reads: BTreeMap<kome::IoId, text::fontfile::FontRead>,
    /// 旗の無いファイルのフォントを登録したことがあるか (初めての登録だけ最後のエラーが違う)。
    #[save(19, absent = false)]
    pub(crate) public_font_added: bool,
    /// 機械のフォントのファイル (プロセスの初めに [`text::system::load`] で読む。システムのフォントを名前で選ぶ)。
    #[save(9)]
    pub system: Vec<text::sysface::FontFile>,
    /// 点の文字の標準のフォント (プロセスの初めに [`text::raster::Rasters::load`] で読む)。
    #[save(10)]
    pub(crate) rasters: text::raster::Rasters,
    /// スレッドの束ねる数 (GdiSetBatchLimit で替えたスレッドだけ)。
    #[save(11)]
    batches: BTreeMap<ThreadId, u32>,
    /// ビットマップの覚え書きの大きさ (SetBitmapDimensionEx で覚えたものだけ)。
    #[save(12)]
    dimensions: BTreeMap<Hgdi, [i32; 2]>,
    /// sRGB のプロファイルの名前を求めたことがあるか (初めてのときだけ最後のエラーが変わる)。
    #[save(13)]
    profile_named: bool,
    /// 色の管理を一度でも ON にできた DC。
    #[save(14)]
    managed: BTreeSet<Hgdi>,
    /// ビットマップの模様のブラシの模様 (ブラシのハンドルごと)。
    #[save(15)]
    tiles: BTreeMap<Hgdi, tile::Tile>,
    /// 書体の列挙が一覧に出す書体。
    #[save(16)]
    pub font_list: sake::run::FontList,
    /// ファイルへ書くメタファイルの DC とメタファイルが持つファイル。
    #[save(22, absent = BTreeMap::new())]
    pub(crate) meta_files: BTreeMap<Hgdi, sake::svc::files::FileKey>,
    /// 閉じるメタファイルの書き込み (要求の番号ごと、[`sake::win::leaf::Reads`])。
    #[save(23, absent = BTreeMap::new())]
    pub(crate) meta_writes: BTreeMap<kome::IoId, metafile::MetaWrite>,
    /// DeleteDC で捨てた拡張メタファイルの DC のハンドル (GetObjectType は ERROR_INVALID_HANDLE で 0)。
    #[save(24, absent = BTreeSet::new())]
    pub(crate) abandoned_dcs: BTreeSet<Hgdi>,
    /// ウィンドウの面。
    #[save(17)]
    pub windows: windowed::WindowSurfaces,
    /// プロセスごとの状態 (動いているプロセスの分)。
    #[save(18)]
    pub local: Local,
}

/// gdi32 の状態のうち、プロセスごとのもの。動くプロセスを替えるときに、状態を持つ側が入れ替える。
#[derive(Debug, Default, Save)]
pub struct Local {
    /// 字の並びを測ったか。
    #[save(1)]
    texts: text::extent::Measured,
}

impl Gdi {
    /// 実行の始めの状態。
    ///
    /// # 契約
    /// - 拒む: 読めない機械のフォントのファイルがあれば `Unsupported::MachineFont` @test(sake::saves a_missing_file_or_font_refuses_the_save)
    /// - 後: 標準のオブジェクトと、`fonts` のフォントと、`options` の大きさの画面だけがある @test(sake::guests stockfont::the_default_host_matches_windows)
    pub fn started(fonts: &[MachineFont<'_>], list: FontList, options: &Options) -> Result<Gdi, End> {
        let mut gdi = Gdi { system: machine_fonts(fonts)?, rasters: text::raster::Rasters::load(fonts, options.code_page)?, font_list: list, windows: windowed::WindowSurfaces::new(options.screen), ..Gdi::default() };
        gdi.use_stock_fonts(options.code_page);
        Ok(gdi)
    }

    /// 標準のフォントを、コードページ `page` の Windows のものにする。
    ///
    /// # 契約
    /// - 後: 932 なら日本語版、1252 なら英語版の Windows の論理フォント。他の標準のオブジェクトは同じ @test(sake::guests stock::the_default_host_matches_windows) @test(sake::guests stock_matches_japanese_windows)
    fn use_stock_fonts(&mut self, page: CodePage) {
        match page {
            CodePage::Western => {}
            CodePage::Japanese => {
                for (index, object) in japanese_stock_fonts() {
                    self.objects.insert(stock(index), object);
                }
            }
        }
    }

    /// 動いているプロセスが、空でない字の並びを測った。その測り方が最後のエラーを 0 にするかを返す ([`text::extent::Measured::clears_error`])。
    pub const fn measured(&mut self, cached: bool) -> bool {
        self.local.texts.clears_error(cached)
    }
}

impl Beneath for Gdi {
    fn lend(gui: &mut dyn Gui, process: kome::ProcessId) -> Option<&mut Gdi> {
        gui.lend(process, Dll::Gdi32)?.downcast_mut()
    }
}

impl Holds<Gdi> for Gdi {
    fn part(&mut self) -> (&mut Gdi, &mut Within) {
        (self, &mut [])
    }
}

impl DllState for Gdi {
    type Lent = Gdi;

    type Side = Within;

    type Under = Within;

    fn lend<'l>(loans: &'l mut Loans<'_>, process: kome::ProcessId) -> Option<Borrowed<'l, Gdi>> {
        Some((<Gdi as Beneath>::lend(loans.gui(), process)?, &mut [], &mut []))
    }

    fn split<'a>(win: &'a mut Windows, lent: &'a mut Gdi) -> (&'a mut Gdi, &'a mut Core) {
        (lent, &mut win.core)
    }

    fn of<'a>(_: &'a Windows, lent: &'a Gdi) -> &'a Gdi {
        lent
    }
}

impl Default for Gdi {
    fn default() -> Gdi {
        // 大きな Object を並べ直すための中間配列を作らず、順に登録する。
        let mut objects = BTreeMap::new();
        for (index, object) in stock_objects() {
            objects.insert(stock(index), object);
        }
        Gdi { objects, handles: Handles::FIRST, fonts_walking: BTreeMap::new(), dead_dcs: BTreeSet::new(), doomed: BTreeSet::new(), memory_texts: BTreeMap::new(), displays: BTreeMap::new(), memfonts: Vec::new(), next_memfont: 1, font_reads: BTreeMap::new(), meta_files: BTreeMap::new(), meta_writes: BTreeMap::new(), abandoned_dcs: BTreeSet::new(), system: Vec::new(), rasters: text::raster::Rasters::default(), batches: BTreeMap::new(), dimensions: BTreeMap::new(), profile_named: false, public_font_added: false, managed: BTreeSet::new(), tiles: BTreeMap::new(), font_list: sake::run::FontList::default(), windows: windowed::WindowSurfaces::new(sake::run::Screen::default()), local: Local::default() }
    }
}

/// 標準のオブジェクトの番号のハンドル。
const fn stock(index: u32) -> Hgdi {
    Hgdi(STOCK_BASE.wrapping_add(index.wrapping_add(1).wrapping_mul(4)))
}

/// システムの色 `index` の消えないブラシのハンドル。
///
/// # 契約
/// - 後: 標準のオブジェクトのハンドルの範囲の中の、番号ごとに違うハンドル @kani(gdi_system_brush_handles)
///
/// 篩型で絞らない: 番号はどの値でも (証明 gdi_system_brush_handles が範囲を確かめる)
const fn system_brush_handle(index: u8) -> Hgdi {
    Hgdi(SYSTEM_BRUSH_BASE.wrapping_add(u32::from_le_bytes([index, 0, 0, 0]).wrapping_mul(4)))
}

impl Gdi {
    /// GetStockObject の番号のハンドル。測った標準のオブジェクトでなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 測った標準のオブジェクトの番号でなければ `None`
    /// - 後: GetStockObject の番号のハンドル @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn stock(&self, index: u32) -> Option<Hgdi> {
        (index <= LAST_STOCK && self.objects.contains_key(&stock(index))).then_some(stock(index))
    }

    /// GetStockObject が NULL を返すと測った番号か。
    ///
    /// # 契約
    /// - 後: guest/stock.golden で NULL だった番号 (-1・9・0x7FFFFFFF) か @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn absent_stock(&self, index: u32) -> bool {
        ABSENT_STOCK.contains(&index)
    }

    /// メモリ DC を消し、そのハンドルを消した DC として覚える。
    ///
    /// # 契約
    /// - 後: `handle` のオブジェクトを除き、消した DC のハンドルに加える @test(sake::guests fontselect::the_default_host_matches_windows)
    /// - 変える: self
    pub fn retire_dc(&mut self, handle: Hgdi) {
        if let Some(Object::Dc(dc)) = self.objects.remove(&handle) {
            for bitmap in dc.states().filter_map(DcState::bitmap) {
                self.set_owner(bitmap, None);
            }
        }
        self.managed.remove(&handle);
        self.dead_dcs.insert(handle);
        self.bury();
    }

    /// DC が作られたときに選ばれているペン。
    ///
    /// # 契約
    /// - 後: BLACK_PEN のハンドル @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub const fn black_pen(&self) -> Hgdi {
        stock(BLACK_PEN)
    }

    /// ペンを選んでいる DC があるか。
    ///
    /// # 契約
    /// - 後: ペン `handle` を選んでいる DC があるか @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub fn pen_in_use(&self, handle: Hgdi) -> bool {
        self.selected(handle, |state| state.pen.handle())
    }

    /// フォントか色空間を、消したものにする (ハンドルは残る)。
    ///
    /// # 契約
    /// - 後: フォントか色空間なら、消したもの (Life::Deleted) にする。他は何もしない @test(sake::guests fontselect::the_default_host_matches_windows)
    /// - 変える: self.objects
    pub fn keep_deleted(&mut self, handle: Hgdi) {
        if let Some(Object::Font(_, life) | Object::ColorSpace(_, life)) = self.objects.get_mut(&handle) {
            *life = Life::Deleted;
        }
    }

    /// DC が作られたときに選ばれている標準のパレット。
    ///
    /// # 契約
    /// - 後: DEFAULT_PALETTE のハンドル @test(the_palette_scenario_translated_matches_windows)
    #[must_use]
    pub const fn default_palette() -> Hgdi {
        stock(DEFAULT_PALETTE)
    }

    /// パレットを選んでいる DC があるか。
    ///
    /// # 契約
    /// - 後: パレット `handle` を選んでいる DC があるか @test(the_palette_scenario_translated_matches_windows)
    #[must_use]
    pub fn palette_in_use(&self, handle: Hgdi) -> bool {
        self.selected(handle, |state| state.palette)
    }

    /// 標準のオブジェクトか、システムの色のブラシか (どちらも消せない)。
    ///
    /// # 契約
    /// - 後: 標準のオブジェクトの範囲にあり登録してあるか (消せない) @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn is_stock(&self, handle: Hgdi) -> bool {
        (STOCK_BASE..FIRST_HANDLE).contains(&handle.0) && self.objects.contains_key(&handle)
    }

    /// DC が作られたときに選ばれているビットマップ。
    ///
    /// # 契約
    /// - 後: DC が作られたときに選ばれているビットマップ @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn default_bitmap(&self) -> Hgdi {
        stock(DEFAULT_BITMAP)
    }

    /// 白のブラシ (DC が作られたときに選ばれている)。
    ///
    /// # 契約
    /// - 後: 白のブラシ (DC が作られたときに選ばれている) @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn white_brush(&self) -> Hgdi {
        stock(WHITE_BRUSH)
    }

    /// ウィンドウのクライアントへ描く DC を作る。原点は 0、ブラシは白、描ける範囲は `system`
    /// (クライアントの座標。`None` ならそのときどきのクライアントの全体)。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: DC のビットマップが選べないか番号が尽きたら `None` で何も変えない
    /// - 後: 原点 0、白のブラシ、描ける範囲 `system` の、ウィンドウのクライアントへ描く DC を登録してハンドルを返す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.handles, self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn window_dc(&mut self, hwnd: Hwnd, system: Option<Region>) -> Option<Hgdi> {
        let dc = self.new_dc(Surface::Window(hwnd), system);
        self.insert(Object::Dc(dc))
    }

    /// ウィンドウのクライアントへ描く DC を作る。[`Gdi::window_dc`] と違い、描ける範囲は後から変わる子のウィンドウを追う
    /// ([`Narrowing::Follows`])。`system` は BeginPaint の更新の領域のような、その上の限り。
    ///
    /// # 契約
    /// - 拒む: DC のビットマップが選べないか番号が尽きたら `None` で何も変えない
    /// - 後: 描ける所の変化を追う、ウィンドウの DC を登録してハンドルを返す @test(sake::guests dcclip::the_default_host_matches_windows)
    /// - 変える: self.handles, self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn client_dc(&mut self, hwnd: Hwnd, system: Option<Region>) -> Option<Hgdi> {
        let mut dc = self.new_dc(Surface::Window(hwnd), system);
        dc.state.narrowing = Narrowing::Follows;
        self.insert(Object::Dc(dc))
    }

    /// ウィンドウの全体へ描く DC を作る。前に [`windowed::WindowSurfaces::frame`] で枠の層を持たせる。
    ///
    /// # 契約
    /// - 拒む: DC のビットマップが選べないか番号が尽きたら `None` で何も変えない
    /// - 後: ウィンドウの全体の DC を登録してハンドルを返す @test(sake::guests windc::the_default_host_matches_windows)
    /// - 変える: self.handles, self.objects
    /// - 失敗: 何も変えない @test(sake::guests windc::the_default_host_matches_windows)
    pub fn whole_dc(&mut self, hwnd: Hwnd) -> Option<Hgdi> {
        let dc = self.new_dc(Surface::Frame(hwnd), None);
        self.insert(Object::Dc(dc))
    }

    /// 画面の DC を作る (GetDC(NULL))。原点は 0、ブラシは白。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: DC のビットマップが選べないか番号が尽きたら `None` で何も変えない
    /// - 後: 原点 0、白のブラシの、画面の DC を登録してハンドルを返す @test(the_screen_scenario_translated_matches_windows)
    /// - 変える: self.handles, self.objects
    /// - 失敗: 何も変えない @test(the_screen_scenario_translated_matches_windows)
    pub fn screen_dc(&mut self) -> Option<Hgdi> {
        let dc = self.new_dc(Surface::Screen, None);
        self.insert(Object::Dc(dc))
    }

    /// 作ったときの DC: 原点 0、clip 無し、白のブラシ、既定のパレット、黒のペン、作ったときの属性。
    ///
    /// # 契約
    /// - 後: 描く先 `surface`、システムの領域 `system` の作ったときの DC @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn new_dc(&self, surface: Surface, system: Option<Region>) -> Box<Dc> {
        Box::new(Dc { state: DcState { surface, brush: self.white_brush(), place: Placement::INITIAL, clip: None, system, palette: Gdi::default_palette(), pen: ChosenPen::new(self.black_pen()), path: Bracket::None, attributes: Attributes::INITIAL, font: ChosenFont::new(stock(SYSTEM_FONT)), narrowing: Narrowing::Fixed }, saved: Vec::new() })
    }

    /// 面の画素 `dib` を描く先にするメモリ DC を貸す (IDirectDrawSurface7 と IDirect3DSurface9 の GetDC)。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きたら `None`
    /// - 後: `dib` のビットマップを選んだ新しい DC @test(sake::guests dddc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — ビットマップを入れた後で DC を入れられなければ、ビットマップを外してから返る
    /// - 順序: ビットマップを入れてから DC を入れる
    #[flux_rs::spec(fn(&mut Self, Dib) -> Option<Lent>)]
    pub fn lend(&mut self, dib: Dib) -> Option<Lent> {
        let bitmap = self.insert(Object::Bitmap(Bitmap::Dib(dib), None))?;
        let dc = self.new_dc(Surface::Bitmap(bitmap), None);
        let Some(dc) = self.insert(Object::Dc(dc)) else {
            self.remove(bitmap);
            return None;
        };
        Some(Lent { dc, bitmap })
    }

    /// 貸した DC とその面のビットマップを消す (ReleaseDC)。画素のメモリは面のものなので返さない。
    ///
    /// # 契約
    /// - 後: 貸した DC と面のビットマップが無い。ゲストが DC に選び直した他のビットマップは残る @test(sake::guests dddc::the_default_host_matches_windows)
    /// - 変える: self
    pub fn take_back(&mut self, lent: &Lent) {
        self.retire_dc(lent.dc);
        self.remove(lent.bitmap);
    }

    /// 画面の DC か。
    ///
    /// # 契約
    /// - 後: 画面の DC なら `true`、他の DC か DC でなければ `false` @test(the_screen_scenario_translated_matches_windows)
    #[must_use]
    pub fn is_screen(&self, handle: Hgdi) -> bool {
        self.dc_ref(handle).is_some_and(|dc| dc.surface == Surface::Screen)
    }

    /// ウィンドウの DC の描く先のウィンドウ。メモリ DC か DC でなければ `None`。
    ///
    /// # 契約
    /// - 拒む: メモリ DC か DC でなければ `None`
    /// - 後: ウィンドウの DC の描く先のウィンドウ @test(the_gui_scenario_matches_windows)
    #[must_use]
    pub fn window_of(&self, handle: Hgdi) -> Option<Hwnd> {
        match self.dc_ref(handle)?.surface {
            Surface::Window(hwnd) | Surface::Frame(hwnd) => Some(hwnd),
            Surface::Bitmap(_) | Surface::Screen => None,
        }
    }

    /// ウィンドウの DC の描く先と描ける範囲を替え、クライアントを描く DC ([`Gdi::client_dc`]) にする。
    ///
    /// # 契約
    /// - 拒む: `handle` がウィンドウの DC でなければ `None` で何も変えない
    /// - 後: 描く先がウィンドウ `hwnd`、描ける範囲が `system` (`None` ならそのときどきのクライアントの全体)。選んだものと属性は変えない @test(sake::guests classdc::the_default_host_matches_windows)
    /// - 変える: self.objects
    /// - 失敗: 何も変えない @test(only_window_dcs_are_aimed)
    pub fn aim(&mut self, handle: Hgdi, hwnd: Hwnd, system: Option<Region>) -> Option<()> {
        let state = self.dc_state_mut(handle)?;
        if !matches!(state.surface, Surface::Window(_)) {
            return None;
        }
        state.surface = Surface::Window(hwnd);
        state.system = system;
        state.narrowing = Narrowing::Follows;
        Some(())
    }

    /// 登録してハンドルを返す。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: DC のビットマップが選べないか番号が尽きたら `None` で何も変えない
    /// - 後: 次の番号に種類の番号を足したハンドルで登録し、そのハンドルを返す。前に返したハンドルは二度と返さない @test(the_gdi_scenario_matches_windows) @kani(gdi_handle_families)
    /// - 変える: self.handles, self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn insert(&mut self, object: Object) -> Option<Hgdi> {
        let handle = self.handles.coming(Family::of(&object))?;
        let next = self.handles.advanced()?;
        if let Object::Dc(dc) = &object && let Some(bitmap) = dc.state.bitmap() {
            if !self.available_bitmap(bitmap, handle) {
                return None;
            }
            self.set_owner(bitmap, Some(handle));
        }
        self.handles = next;
        self.objects.insert(handle, object);
        Some(handle)
    }

    /// オブジェクト。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: オブジェクト @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn get(&self, handle: Hgdi) -> Option<&Object> {
        self.objects.get(&handle)
    }

    /// オブジェクトを書き換える。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 書き換えられるオブジェクトを貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn get_mut(&mut self, handle: Hgdi) -> Option<&mut Object> {
        self.objects.get_mut(&handle)
    }

    /// 消す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None` で何も変えない
    /// - 後: 消して、そのオブジェクトを返す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn remove(&mut self, handle: Hgdi) -> Option<Object> {
        let object = self.objects.remove(&handle)?;
        self.dimensions.remove(&handle);
        self.tiles.remove(&handle);
        self.doomed.remove(&handle);
        self.forget_texts(handle);
        if matches!(object, Object::Dc(_)) {
            self.bury();
        }
        Some(object)
    }

    /// DC の状態。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`
    /// - 後: DC の現在の状態の写し (SaveDC の積み場は写さない) @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn dc(&self, handle: Hgdi) -> Option<DcState> {
        self.dc_ref(handle).cloned()
    }

    /// DC の現在の状態。SaveDC の積み場は貸さない。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`
    /// - 後: DC の現在の状態を貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: なし
    #[must_use]
    pub fn dc_ref(&self, handle: Hgdi) -> Option<&DcState> {
        match self.objects.get(&handle) {
            Some(Object::Dc(dc)) => Some(&dc.state),
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(..) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }

    /// DC のオブジェクトを書き換える (現在の状態と SaveDC の積み場)。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`
    /// - 後: 書き換えられる DC のオブジェクトを貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    fn dc_object_mut(&mut self, handle: Hgdi) -> Option<&mut Dc> {
        match self.objects.get_mut(&handle) {
            Some(Object::Dc(dc)) => Some(dc),
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(..) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }

    /// DC の現在の状態を書き換える。SaveDC の積み場は貸さない。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`
    /// - 後: 書き換えられる現在の状態を貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn dc_state_mut(&mut self, handle: Hgdi) -> Option<&mut DcState> {
        match self.objects.get_mut(&handle) {
            Some(Object::Dc(dc)) => Some(&mut dc.state),
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(..) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }

    /// ハンドルの領域。
    ///
    /// # 契約
    /// - 拒む: 領域でなければ `None`
    /// - 後: 領域 @test(sake::guests gdirgn::the_default_host_matches_windows)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(sake::guests gdirgn::the_default_host_matches_windows)
    #[must_use]
    pub fn region(&self, handle: Hgdi) -> Option<&Held> {
        match self.objects.get(&handle) {
            Some(Object::Region(region)) => Some(region),
            _ => None,
        }
    }

    /// ビットマップ。
    ///
    /// # 契約
    /// - 拒む: ビットマップでなければ `None`
    /// - 後: ビットマップ @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        match self.objects.get(&handle) {
            Some(Object::Bitmap(bitmap, _)) => Some(bitmap),
            Some(Object::Brush(_) | Object::Dc(_) | Object::Palette(..) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }

    /// 装置のビットマップを書き換える。
    ///
    /// # 契約
    /// - 拒む: 装置のビットマップでなければ `None`
    /// - 後: 書き換えられる装置のビットマップを貸す @test(sake::guests devbitmap::the_default_host_matches_windows)
    /// - 変える: self.objects
    pub fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device> {
        match self.objects.get_mut(&handle) {
            Some(Object::Bitmap(Bitmap::Device(device), _)) => Some(device),
            Some(Object::Bitmap(Bitmap::Default | Bitmap::Dib(_) | Bitmap::Artwork(_), _) | Object::Brush(_) | Object::Dc(_) | Object::Palette(..) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }

    /// DC が選んでいる DIB。
    ///
    /// # 契約
    /// - 拒む: DC が DIB を選んでいなければ `None`
    /// - 後: DC が選んでいる DIB @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn dib_of(&self, dc: &DcState) -> Option<&Dib> {
        match self.bitmap(dc.bitmap()?)? {
            Bitmap::Dib(dib) => Some(dib),
            Bitmap::Default | Bitmap::Device(_) | Bitmap::Artwork(_) => None,
        }
    }

    /// ブラシを選んでいる DC があるか。
    ///
    /// # 契約
    /// - 後: ブラシ `handle` を選んでいる DC があるか @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn brush_in_use(&self, handle: Hgdi) -> bool {
        self.selected(handle, |state| state.brush)
    }
}

sake::portable_low!(Hgdi);

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod state_tests;

/// この DLL の関数の表。この crate の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &attrs::APIS,
    &charset::APIS,
    &colorspace::APIS,
    &dcattr::APIS,
    &device::APIS,
    &display::APIS,
    &mapping::APIS,
    &making::APIS,
    &metafile::APIS,
    &object::APIS,
    &palette::APIS,
    &pen::APIS,
    &pixelformat::APIS,
    &path::APIS,
    &regions::APIS,
    &syspalette::APIS,
    &tile::APIS,
    &text::APIS,
    &text::extent::APIS,
    &text::draw::APIS,
    &text::font::APIS,
    &text::outline::APIS,
    &text::widths::APIS,
    &text::extents::APIS,
    &text::tables::APIS,
    &text::fontlist::APIS,
    &text::outlinetm::APIS,
    &text::glyphform::APIS,
    &text::fontfile::APIS,
];

impl sake::win::ctx::SetsLastError for Gdi {}
