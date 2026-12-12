//! GDI: メモリ DC、DIB セクション、ブラシ。関数は [`api`]、画素の規則は [`surface`]。
//!
//! DIB の画素はゲストのメモリにあり、GDI の関数は呼ぶたびにそのメモリを読んで書く。だから
//! ゲストが直に書いた内容は、GdiFlush の有無に関わらず次の GDI の関数から見える (Windows も
//! DIB セクションへの描画を GdiFlush までに必ず終える)。

pub mod api;
pub mod blend;
pub(crate) mod attrs;
pub mod device;
mod draw;
pub(crate) use draw::erase_background;
pub mod font;
pub mod fontlist;
pub(crate) mod colormap;
pub(crate) mod dibcopy;
pub mod object;
pub mod palette;
mod path;
mod pathflat;
pub(crate) mod pathrec;
pub mod pen;
pub mod regions;
pub mod surface;
pub(crate) mod text;
pub mod ttf;
pub(crate) mod textdraw;
pub(crate) mod textfont;
pub(crate) mod xform;

pub(crate) use draw::{fill_rect, frame_rect, invert_rect};
pub(crate) use draw::draw_bitmap;

use std::collections::{BTreeMap, BTreeSet};

use kome::ThreadId;

use crate::guest::Va;
use crate::win::user::Hwnd;
use font::Font;
use pen::Pen;
use surface::{Layout, Quad, Region, Rgb};

include!(concat!(env!("OUT_DIR"), "/stock_table.rs"));

/// GDI のオブジェクトのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hgdi(pub u32);

/// 標準のオブジェクトのハンドルの基 (GetStockObject の番号 i は基 + 4 (i + 1))。
const STOCK_BASE: u32 = 0x0090_0000;
/// 作ったオブジェクトの最初のハンドル。
const FIRST_HANDLE: u32 = 0x0100_0004;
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Brush {
    /// 一色。
    Solid(Rgb),
    /// 何も塗らない (NULL_BRUSH)。
    Hollow,
    /// 網かけ (CreateHatchBrush)。形は 0..=5 (HS_HORIZONTAL..HS_DIAGCROSS)。
    Hatch(Rgb, u32),
    /// ビットマップの模様 (CreateDIBPatternBrushPt): 作ったときに写した上から下の行順の色を
    /// ビットマップの大きさで並べたもの (8x8 に切らない — 実機は大きさのままタイルに並べる)。
    Dib {
        /// 模様の幅 (ビットマップの幅)。
        width: u32,
        /// 模様の高さ (ビットマップの高さ)。
        height: u32,
        /// 上から下の行順の色。
        cells: std::rc::Rc<[Rgb]>,
        /// 4 バイト目 (32 ビットのビットマップだけ — 実機はブラシに残す bbprobe12)。他は空。
        alpha: std::rc::Rc<[u8]>,
    },
}

/// DIB セクション。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dib {
    /// 画素のメモリ (ゲストの中)。
    pub bits: Va,
    /// 確保したメモリの長さ (ページの倍数)。
    pub mapped: u32,
    /// 大きさと並び。
    pub layout: Layout,
    /// 色表 (8 ビットのとき)。
    pub palette: Vec<Quad>,
}

/// ビットマップ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bitmap {
    /// DC の作成時に選ばれている 1×1 の白黒ビットマップ。
    Default,
    /// DIB セクション。
    Dib(Dib),
    /// 装置のビットマップ (CreateCompatibleBitmap)。画素は sake の中に持つ。
    Device(Device),
}

/// 装置のビットマップの形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// 画面と同じ 32 ビット (画面かウィンドウの DC から作った)。
    Screen,
    /// 白黒の 1 ビット (既定のビットマップを選んだメモリ DC から作った)。
    Mono,
}

/// 装置のビットマップ: 大きさ、形式、上の行から並べた画素の色。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 形式。
    pub format: Format,
    /// 画素の色 (幅 × 高さ、上の行から)。
    pub pixels: Vec<surface::Rgb>,
}

/// DC が描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// メモリ DC が選んでいるビットマップ。
    Bitmap(Hgdi),
    /// ウィンドウのクライアント (GetDC・BeginPaint・WM_ERASEBKGND の DC)。
    Window(Hwnd),
    /// 画面 (GetDC(NULL) の DC)。
    Screen,
}

/// 世界の変換の行列 (XFORM — 値は単精度浮動小数点のビット列)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xform {
    /// 1 行 1 列。
    pub m11: u32,
    /// 1 行 2 列。
    pub m12: u32,
    /// 2 行 1 列。
    pub m21: u32,
    /// 2 行 2 列。
    pub m22: u32,
    /// 平行移動の x。
    pub dx: u32,
    /// 平行移動の y。
    pub dy: u32,
}

impl Xform {
    /// 単位行列。
    pub const IDENTITY: Xform = Xform { m11: 0x3F80_0000, m12: 0, m21: 0, m22: 0x3F80_0000, dx: 0, dy: 0 };
}

/// 写像の状態 (マッピングモード・伸幅・世界の変換)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// マッピングモード (SetMapMode の値。作ったときは MM_TEXT = 1)。
    pub mode: i32,
    /// ウィンドウの伸幅。
    pub window_ext: (i32, i32),
    /// ビューポートの伸幅。
    pub viewport_ext: (i32, i32),
    /// グラフィックスモード (SetGraphicsMode の値。作ったときは GM_COMPATIBLE = 1)。
    pub graphics: i32,
    /// 世界の変換 (作ったときは単位行列)。
    pub world: Xform,
    /// ビューポートの伸幅を自分で据えたか (MM_ISOTROPIC の調整のタイミングに使う)。
    pub viewport_explicit: bool,
    /// ウィンドウの伸幅を自分で据えたか (MM_ISOTROPIC の調整のタイミングに使う)。
    pub window_explicit: bool,
}

impl Mapping {
    /// 作ったときの写像 (MM_TEXT・1:1・GM_COMPATIBLE・単位行列)。
    pub const INITIAL: Mapping = Mapping { mode: 1, window_ext: (1, 1), viewport_ext: (1, 1), graphics: 1, world: Xform::IDENTITY, viewport_explicit: false, window_explicit: false };
}



/// SaveDC が保存する DC の状態。
#[derive(Debug, PartialEq, Eq)]
pub struct DcState {
    /// 描く先。
    pub surface: Surface,
    /// 選んでいるブラシ。
    pub brush: Hgdi,
    /// ビューポートの原点。
    pub viewport: (i32, i32),
    /// ウィンドウの原点。
    pub window: (i32, i32),
    /// アプリの clip の領域 (装置の座標)。無ければ面の全体。
    pub clip: Option<Region>,
    /// システムの領域 (ウィンドウの DC の描ける範囲。BeginPaint なら更新の領域)。メモリ DC は `None`。
    pub system: Option<Region>,
    /// 選んでいる論理パレット (作ったときは DEFAULT_PALETTE)。
    pub palette: Hgdi,
    /// 選んでいるペン (作ったときは BLACK_PEN)。
    pub pen: Hgdi,
    /// 背景の色と形、文字の色、ブラシの原点、ペンの位置。
    pub attributes: Attributes,
    /// 選んでいるフォント (作ったときは SYSTEM_FONT)。
    pub font: Hgdi,
    /// 写像の状態。
    pub mapping: Mapping,
    /// パス (BeginPath の記録か EndPath の後の閉じたもの)。
    pub path: Option<path::PathData>,
    /// ミターの限界 (f32 のビット。作ったときは 10.0)。
    pub miter_limit: u32,
}

/// DC の属性 (guest/dcstate.golden: 作ったときは背景が白で OPAQUE、文字が黒、原点と位置が 0)。値は確かめずに覚える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attributes {
    /// 背景の色 (SetBkColor の値そのまま)。
    pub background: u32,
    /// 背景の形 (SetBkMode の値そのまま)。
    pub mode: u32,
    /// 文字の色 (SetTextColor の値そのまま)。
    pub text: u32,
    /// ブラシの原点。
    pub brush_origin: [i32; 2],
    /// ペンの位置。
    pub position: [i32; 2],
    /// 伸縮の形 (SetStretchBltMode の値そのまま。作ったときは BLACKONWHITE = 1)。
    pub stretch: u32,
    /// 多角形の塗りの形 (SetPolyFillMode の値そのまま。作ったときは ALTERNATE = 1)。
    pub polyfill: u32,
    /// ペンの混ぜ方 (SetROP2 の値そのまま。作ったときは R2_COPYPEN = 13)。
    pub rop2: u32,
    /// 破線の位相 (最後に位置を動かしてから線の主軸に進んだ画素数。MoveToEx で 0 に戻る)。
    pub dash: u32,
    /// 文字の揃え (SetTextAlign の値そのまま。作ったときは 0。guest/gditext.golden)。
    pub align: u32,
    /// 文字の間隔 (SetTextCharacterExtra の値そのまま。作ったときは 0。guest/gditext.golden)。
    pub extra: i32,
    /// 円弧の向き (SetArcDirection の 1 か 2。作ったときは反時計回りの 1。guest/gditext.golden)。
    pub arc_direction: u32,
}

/// OPAQUE。
const OPAQUE: u32 = 2;

impl Attributes {
    /// 作ったときの属性。
    pub const INITIAL: Attributes = Attributes { background: 0x00FF_FFFF, mode: OPAQUE, text: 0, brush_origin: [0, 0], position: [0, 0], stretch: 1, polyfill: 1, rop2: 13, dash: 0, align: 0, extra: 0, arc_direction: 1 };
}

/// 導いた `Clone` (組の欄 `(i32, i32)` の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for DcState {
    fn clone(&self) -> DcState {
        DcState { surface: self.surface, brush: self.brush, viewport: self.viewport, window: self.window, clip: self.clip.clone(), system: self.system.clone(), palette: self.palette, pen: self.pen, attributes: self.attributes, font: self.font, mapping: self.mapping, path: self.path.clone(), miter_limit: self.miter_limit }
    }
}

impl DcState {
    /// 領域を除いた現在の状態。描画の間に持つ写しでは、clip は描画先の `Target` が重ねたものを持つ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 領域以外は同じで、アプリとシステムの clip は `None` @test(the_gdi_scenario_matches_windows)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn without_clips(&self) -> DcState {
        DcState { surface: self.surface, brush: self.brush, viewport: self.viewport, window: self.window, clip: None, system: None, palette: self.palette, pen: self.pen, attributes: self.attributes, font: self.font, mapping: self.mapping, path: self.path.clone(), miter_limit: self.miter_limit }
    }

    /// メモリ DC が選んでいるビットマップ。ウィンドウの DC なら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: ウィンドウの DC なら `None`
    /// - 後: メモリ DC が選んでいるビットマップ @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn bitmap(&self) -> Option<Hgdi> {
        match self.surface {
            Surface::Bitmap(bitmap) => Some(bitmap),
            Surface::Window(_) | Surface::Screen => None,
        }
    }

    /// 論理の座標を装置の座標にする: 世界の変換を掛け、ウィンドウの原点を引き、伸幅の比で
    /// スケールし、ビューポートの原点を足す。途中は丸めず最後に一度だけ最近接に丸める
    /// (kikizake xform worldorg-0: 世界の変換の -3.5 を先に丸めると原点の +16 で 12 になるが、
    /// 実機は最後の 12.5 を丸めて 13)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 装置の座標 = 写像のパイプラインの出力 (あふれは飽和) @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn device(&self, x: i32, y: i32) -> (i64, i64) {
        // 単位行列では浮動小数点を経ない整数の近道を取る — 画素ごとに呼ばれるので、
        // 大きい楕円で何倍も遅くなるのを避ける。
        let identity = self.mapping.world.m11 == 0x3F80_0000
            && self.mapping.world.m22 == 0x3F80_0000
            && self.mapping.world.m12 == 0
            && self.mapping.world.m21 == 0
            && self.mapping.world.dx == 0
            && self.mapping.world.dy == 0;
        if identity && self.mapping.viewport_ext == self.mapping.window_ext {
            return (
                i64::from(x).saturating_sub(i64::from(self.window.0)).saturating_add(i64::from(self.viewport.0)),
                i64::from(y).saturating_sub(i64::from(self.window.1)).saturating_add(i64::from(self.viewport.1)),
            );
        }
        let (xf, yf) = if identity {
            (f64::from(x), f64::from(y))
        } else {
            xform::world_transform(&self.mapping.world, x, y)
        };
        let axis = |value: f64, window: i32, viewport_ext: i32, window_ext: i32, viewport: i32| -> i64 {
            let shifted = value - f64::from(window);
            let scaled = if viewport_ext == window_ext {
                shifted
            } else if window_ext == 0 {
                0.0
            } else {
                shifted * f64::from(viewport_ext) / f64::from(window_ext)
            };
            let total = scaled + f64::from(viewport);
            // 最近接で半は常に上へ (floor(v + 0.5) — kikizake xform worldorg-0: 12.5 は 13 で -6.5 は -6、
            // aniso-3 の -22.5 は -22)。
            return xform::round_half_up(total);
        };
        (
            axis(xf, self.window.0, self.mapping.viewport_ext.0, self.mapping.window_ext.0, self.viewport.0),
            axis(yf, self.window.1, self.mapping.viewport_ext.1, self.mapping.window_ext.1, self.viewport.1),
        )
    }
}

/// DC。現在の状態に加えて、SaveDC で積んだ状態をその DC 自身が持つ。
///
/// 積み場は DC の状態ではないので、SaveDC の写しには入らない。DC を消せば積み場も
/// そのオブジェクトと一緒に消える。
#[derive(Debug, PartialEq, Eq)]
pub struct Dc {
    /// 現在の状態。
    pub state: DcState,
    /// SaveDC で積んだ状態 (深さは 1 始まりで、積んだ数)。RestoreDC で戻すと、戻した深さとその上は捨てる。
    pub saved: Vec<DcState>,
}

/// 現在の状態と積み場を写す。読むだけの API は [`Gdi::dc`] で積み場を写さない。
impl Clone for Dc {
    fn clone(&self) -> Dc {
        Dc { state: self.state.clone(), saved: self.saved.clone() }
    }
}

/// GDI のオブジェクト。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Object {
    /// メモリ DC。
    Dc(Dc),
    /// ビットマップ。選ばれている DC があればその DC。
    Bitmap(Bitmap, Option<Hgdi>),
    /// ブラシ。
    Brush(Brush),
    /// 論理パレットの項目 (PALETTEENTRY の 4 バイトをそのまま。peFlags も変えない)。
    Palette(Vec<u32>),
    /// ペンと、DC に選んだまま消したか。
    Pen(Pen, Life),
    /// 論理フォント。
    /// 論理フォント。消したフォントも GetObjectType は OBJ_FONT のまま残る (guest/fontselect.golden)。
    Font(Font, Life),
    /// 既定の色空間 (標準のオブジェクトの番号 20)。
    ColorSpace,
    /// 領域。常に正規の形 (走査線の分解) で持つ。
    Region(Region),
}

/// ペンかフォントが消されたか。DC に選んだまま DeleteObject したペンは、Windows では TRUE を返した後もペンのまま残り
/// (GetObjectType は 1)、もう一度の DeleteObject は FALSE (選ぶのをやめた後も同じ)。DeleteObject したフォントは選んで
/// いてもいなくても GetObjectType が 6 のまま残り、選べない (guest/fontselect.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// 使える。
    Live,
    /// 消した (ペンは DC に選んだまま消したときだけ)。
    Deleted,
}

/// GDI の全てのオブジェクト。
#[derive(Debug)]
pub struct Gdi {
    objects: BTreeMap<Hgdi, Object>,
    next: u32,
    /// スレッドごとの途中の書体の列挙 (EnumFontFamiliesExA、呼び戻しの中の列挙は後ろに積む)。
    pub(crate) fonts_walking: BTreeMap<ThreadId, Vec<fontlist::Walk>>,
    /// DeleteDC で消したメモリ DC のハンドル (ハンドルは使い回さない。SelectObject は ERROR_INVALID_PARAMETER で断る)。
    dead_dcs: BTreeSet<Hgdi>,
    /// AddFontMemResourceEx で登録したフォント (ハンドルと読んだフォント)。同じフォントを重ねて登録できる (参照で数える)。
    pub(crate) memfonts: Vec<(u32, ttf::Ttf)>,
    /// メモリフォントのハンドルの次の値 (1 始まりで減らない)。
    pub(crate) next_memfont: u32,
}

impl Default for Gdi {
    fn default() -> Gdi {
        let objects = stock_objects().into_iter().map(|(index, object)| (stock(index), object)).collect();
        Gdi { objects, next: FIRST_HANDLE, fonts_walking: BTreeMap::new(), dead_dcs: BTreeSet::new(), memfonts: Vec::new(), next_memfont: 1 }
    }
}

/// 標準のオブジェクトの番号のハンドル。
///
/// # 契約
/// - 前: なし
/// - 後: 標準のオブジェクトの番号 `index` のハンドル
const fn stock(index: u32) -> Hgdi {
    Hgdi(STOCK_BASE.wrapping_add(index.wrapping_add(1).wrapping_mul(4)))
}

impl Gdi {
    /// GetStockObject の番号のハンドル。測った標準のオブジェクトでなければ `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 測った標準のオブジェクトの番号でなければ `None`
    /// - 後: GetStockObject の番号のハンドル @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub fn stock(&self, index: u32) -> Option<Hgdi> {
        (index <= LAST_STOCK && self.objects.contains_key(&stock(index))).then_some(stock(index))
    }

    /// GetStockObject が NULL を返すと測った番号か。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: guest/stock.golden で NULL だった番号 (-1・9・0x7FFFFFFF) か @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub fn absent_stock(&self, index: u32) -> bool {
        ABSENT_STOCK.contains(&index)
    }

    /// メモリ DC を消し、そのハンドルを消した DC として覚える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `handle` のオブジェクトを除き、消した DC のハンドルに加える @test(sake::fontselect fontselect::the_default_host_matches_windows)
    /// - 変える: self.objects, self.dead_dcs
    pub fn retire_dc(&mut self, handle: Hgdi) {
        let bitmap = match self.objects.get(&handle) {
            Some(Object::Dc(dc)) => dc.state.bitmap(),
            _ => None,
        };
        if let Some(bitmap) = bitmap {
            self.set_owner(bitmap, None);
        }
        self.objects.remove(&handle);
        self.dead_dcs.insert(handle);
    }

    /// DeleteDC で消した DC のハンドルか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `retire_dc` で消した DC のハンドルなら `true` @test(sake::fontselect fontselect::the_default_host_matches_windows)
    #[must_use]
    pub fn is_dead_dc(&self, handle: Hgdi) -> bool {
        self.dead_dcs.contains(&handle)
    }

    /// DC が作られたときに選ばれているペン。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: BLACK_PEN のハンドル @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub const fn black_pen(&self) -> Hgdi {
        stock(BLACK_PEN)
    }

    /// ペンを選んでいる DC があるか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ペン `handle` を選んでいる DC があるか @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub fn pen_in_use(&self, handle: Hgdi) -> bool {
        self.objects.values().any(|object| matches!(object, Object::Dc(dc) if dc.state.pen == handle))
    }

    /// ペンかフォントを、消したものにする (ハンドルは残る)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ペンかフォントなら、消したもの (Life::Deleted) にする。他は何もしない @test(the_stock_scenario_translated_matches_windows) @test(sake::fontselect fontselect::the_default_host_matches_windows)
    /// - 変える: self.objects
    pub fn keep_deleted(&mut self, handle: Hgdi) {
        if let Some(Object::Pen(_, life) | Object::Font(_, life)) = self.objects.get_mut(&handle) {
            *life = Life::Deleted;
        }
    }

    /// DC が作られたときに選ばれている標準のパレット。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: DEFAULT_PALETTE のハンドル @test(the_palette_scenario_translated_matches_windows)
    #[must_use]
    pub const fn default_palette(&self) -> Hgdi {
        stock(DEFAULT_PALETTE)
    }

    /// 論理パレットの項目。パレットでなければ `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 論理パレットでなければ `None`
    /// - 後: `handle` が論理パレットならその項目 @test(the_palette_scenario_translated_matches_windows)
    #[must_use]
    pub fn palette(&self, handle: Hgdi) -> Option<&[u32]> {
        match self.objects.get(&handle) {
            Some(Object::Palette(entries)) => Some(entries),
            Some(Object::Dc(_) | Object::Bitmap(..) | Object::Brush(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// パレットを選んでいる DC があるか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: パレット `handle` を選んでいる DC があるか @test(the_palette_scenario_translated_matches_windows)
    #[must_use]
    pub fn palette_in_use(&self, handle: Hgdi) -> bool {
        self.objects.values().any(|object| matches!(object, Object::Dc(dc) if dc.state.palette == handle))
    }

    /// 標準のオブジェクトか (消せない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 標準のオブジェクトの範囲にあり登録してあるか (消せない) @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn is_stock(&self, handle: Hgdi) -> bool {
        (STOCK_BASE..FIRST_HANDLE).contains(&handle.0) && self.objects.contains_key(&handle)
    }

    /// DC が作られたときに選ばれているビットマップ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: DC が作られたときに選ばれているビットマップ @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn default_bitmap(&self) -> Hgdi {
        stock(DEFAULT_BITMAP)
    }

    /// 白のブラシ (DC が作られたときに選ばれている)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 白のブラシ (DC が作られたときに選ばれている) @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn white_brush(&self) -> Hgdi {
        stock(WHITE_BRUSH)
    }

    /// ウィンドウのクライアントへ描く DC を作る。原点は 0、ブラシは白、描ける範囲は `system`
    /// (クライアントの座標)。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 番号が尽きたら `None` で何も変えない
    /// - 後: 原点 0、白のブラシ、描ける範囲 `system` の、ウィンドウのクライアントへ描く DC を登録してハンドルを返す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.next, self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn window_dc(&mut self, hwnd: Hwnd, system: Region) -> Option<Hgdi> {
        let dc = self.new_dc(Surface::Window(hwnd), Some(system));
        self.insert(Object::Dc(dc))
    }

    /// 画面の DC を作る (GetDC(NULL))。原点は 0、ブラシは白。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 番号が尽きたら `None` で何も変えない
    /// - 後: 原点 0、白のブラシの、画面の DC を登録してハンドルを返す @test(the_screen_scenario_translated_matches_windows)
    /// - 変える: self.next, self.objects
    /// - 失敗: 何も変えない @test(the_screen_scenario_translated_matches_windows)
    pub fn screen_dc(&mut self) -> Option<Hgdi> {
        let dc = self.new_dc(Surface::Screen, None);
        self.insert(Object::Dc(dc))
    }

    /// 作ったときの DC: 原点 0、clip 無し、白のブラシ、既定のパレット、黒のペン、作ったときの属性。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 描く先 `surface`、システムの領域 `system` の作ったときの DC @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn new_dc(&self, surface: Surface, system: Option<Region>) -> Dc {
        Dc { state: DcState { surface, brush: self.white_brush(), viewport: (0, 0), window: (0, 0), clip: None, system, palette: self.default_palette(), pen: self.black_pen(), attributes: Attributes::INITIAL, font: stock(SYSTEM_FONT), mapping: Mapping::INITIAL, path: None, miter_limit: 0x4120_0000 }, saved: Vec::new() }
    }

    /// 画面の DC か。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 画面の DC なら `true`、他の DC か DC でなければ `false` @test(the_screen_scenario_translated_matches_windows)
    #[must_use]
    pub fn is_screen(&self, handle: Hgdi) -> bool {
        self.dc_ref(handle).is_some_and(|dc| dc.surface == Surface::Screen)
    }

    /// ウィンドウの DC の描く先のウィンドウ。メモリ DC か DC でなければ `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: メモリ DC か DC でなければ `None`
    /// - 後: ウィンドウの DC の描く先のウィンドウ @test(the_gui_scenario_matches_windows)
    #[must_use]
    pub fn window_of(&self, handle: Hgdi) -> Option<Hwnd> {
        match self.dc_ref(handle)?.surface {
            Surface::Window(hwnd) => Some(hwnd),
            Surface::Bitmap(_) | Surface::Screen => None,
        }
    }

    /// ウィンドウの DC を全て消す (ウィンドウの破棄)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ウィンドウ `hwnd` の DC を全て消す (他は残す) @test(the_gui_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn forget_window(&mut self, hwnd: Hwnd) {
        self.objects.retain(|_, object| !matches!(object, Object::Dc(Dc { state: DcState { surface: Surface::Window(owner), .. }, .. }) if *owner == hwnd));
    }

    /// 登録してハンドルを返す。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 番号が尽きたら `None` で何も変えない
    /// - 後: 次の番号で登録し、そのハンドルを返す (番号は 4 ずつ増える) @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.next, self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn insert(&mut self, object: Object) -> Option<Hgdi> {
        let handle = Hgdi(self.next);
        self.next = self.next.checked_add(4)?;
        self.objects.insert(handle, object);
        Some(handle)
    }

    /// オブジェクト。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 無ければ `None`
    /// - 後: オブジェクト @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn get(&self, handle: Hgdi) -> Option<&Object> {
        self.objects.get(&handle)
    }

    /// オブジェクトを書き換える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 無ければ `None`
    /// - 後: 書き換えられるオブジェクトを貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn get_mut(&mut self, handle: Hgdi) -> Option<&mut Object> {
        self.objects.get_mut(&handle)
    }

    /// 消す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 無ければ `None` で何も変えない
    /// - 後: 消して、そのオブジェクトを返す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn remove(&mut self, handle: Hgdi) -> Option<Object> {
        self.objects.remove(&handle)
    }

    /// DC の状態。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: DC でなければ `None`
    /// - 後: DC の現在の状態の写し (SaveDC の積み場は写さない) @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn dc(&self, handle: Hgdi) -> Option<DcState> {
        self.dc_ref(handle).cloned()
    }

    /// DC の現在の状態。SaveDC の積み場は貸さない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: DC でなければ `None`
    /// - 後: DC の現在の状態を貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: なし
    #[must_use]
    pub fn dc_ref(&self, handle: Hgdi) -> Option<&DcState> {
        match self.objects.get(&handle) {
            Some(Object::Dc(dc)) => Some(&dc.state),
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// DC のオブジェクトを書き換える (現在の状態と SaveDC の積み場)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: DC でなければ `None`
    /// - 後: 書き換えられる DC のオブジェクトを貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    fn dc_object_mut(&mut self, handle: Hgdi) -> Option<&mut Dc> {
        match self.objects.get_mut(&handle) {
            Some(Object::Dc(dc)) => Some(dc),
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// DC の現在の状態を書き換える。SaveDC の積み場は貸さない。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: DC でなければ `None`
    /// - 後: 書き換えられる現在の状態を貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn dc_state_mut(&mut self, handle: Hgdi) -> Option<&mut DcState> {
        match self.objects.get_mut(&handle) {
            Some(Object::Dc(dc)) => Some(&mut dc.state),
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// ブラシ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: ブラシでなければ `None`
    /// - 後: ブラシ @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn brush(&self, handle: Hgdi) -> Option<Brush> {
        match self.objects.get(&handle) {
            Some(Object::Brush(brush)) => Some(brush.clone()),
            Some(Object::Bitmap(..) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// ハンドルの領域。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 領域でなければ `None`
    /// - 後: 領域 @test(the_gdirgn_scenario_matches_windows)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(the_gdirgn_scenario_matches_windows)
    #[must_use]
    pub fn region(&self, handle: Hgdi) -> Option<&Region> {
        match self.objects.get(&handle) {
            Some(Object::Region(region)) => Some(region),
            _ => None,
        }
    }

    /// ハンドルのペン。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: ペンなら中身。違うものか無ければ `None` @test(sake::gdiline gdiline::the_gdiline_scenario_matches_windows)
    pub fn pen(&self, handle: Hgdi) -> Option<Pen> {
        match self.objects.get(&handle) {
            Some(Object::Pen(pen, _)) => Some(*pen),
            _ => None,
        }
    }

    /// ビットマップ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: ビットマップでなければ `None`
    /// - 後: ビットマップ @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        match self.objects.get(&handle) {
            Some(Object::Bitmap(bitmap, _)) => Some(bitmap),
            Some(Object::Brush(_) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// 装置のビットマップを書き換える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 装置のビットマップでなければ `None`
    /// - 後: 書き換えられる装置のビットマップを貸す @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
    /// - 変える: self.objects
    pub fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device> {
        match self.objects.get_mut(&handle) {
            Some(Object::Bitmap(Bitmap::Device(device), _)) => Some(device),
            Some(Object::Bitmap(Bitmap::Default | Bitmap::Dib(_), _) | Object::Brush(_) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// DC が選んでいる DIB。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: DC が DIB を選んでいなければ `None`
    /// - 後: DC が選んでいる DIB @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn dib_of(&self, dc: &DcState) -> Option<&Dib> {
        match self.bitmap(dc.bitmap()?)? {
            Bitmap::Dib(dib) => Some(dib),
            Bitmap::Default | Bitmap::Device(_) => None,
        }
    }

    /// DIB の色表を書き換える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: DIB でなければ `None`
    /// - 後: 書き換えられる DIB の色表を貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn palette_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<Quad>> {
        match self.objects.get_mut(&handle) {
            Some(Object::Bitmap(Bitmap::Dib(dib), _)) => Some(&mut dib.palette),
            Some(Object::Bitmap(Bitmap::Default | Bitmap::Device(_), _) | Object::Brush(_) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// DC の現在の状態をその DC の積み場へ写し、深さ (1 始まり) を返す。
    ///
    /// 積み場は DC のオブジェクトの中にある。写しには積み場自身を入れないので、深さに関係なく
    /// 1 段の大きさで済む。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: DC でなければ `None` で何も変えない
    /// - 後: DC なら状態を積んで深さを返す @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn save_dc(&mut self, handle: Hgdi) -> Option<u32> {
        let dc = self.dc_object_mut(handle)?;
        dc.saved.push(dc.state.clone());
        Some(u32::try_from(dc.saved.len()).unwrap_or(u32::MAX))
    }

    /// DC を保存していた状態に戻し、ビットマップの持ち主も DC の描く先と一致させる。
    ///
    /// SelectObject と同じく、前のビットマップを放してから戻した先のビットマップをこの DC のものにする。
    /// 標準のビットマップには持ち主を付けない。戻した深さとその上は積み場から捨てる。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: DC でなければ `None`、戻す先が無ければ `Some(false)` で何も変えない
    /// - 後: 戻せれば状態を戻して `Some(true)` @test(sake::gditext gditext::the_gditext_scenario_matches_windows) @test(saved_states_restore_bitmap_owner)
    /// - 変える: self.objects
    pub fn restore_dc(&mut self, handle: Hgdi, level: i32) -> Option<bool> {
        let (index, previous, next) = {
            let Some(Object::Dc(dc)) = self.objects.get(&handle) else {
                return None;
            };
            let len = i64::try_from(dc.saved.len()).unwrap_or(i64::MAX);
            // 戻した後の積み場の深さ: 正なら level - 1、負なら len + level。
            let rest = if level > 0 { i64::from(level).saturating_sub(1) } else { len.saturating_add(i64::from(level)) };
            if level == 0 || rest < 0 || rest >= len {
                return Some(false);
            }
            let index = usize::try_from(rest).unwrap_or(usize::MAX);
            let snapshot = dc.saved.get(index)?;
            (index, dc.state.bitmap(), snapshot.bitmap())
        };
        let dc = self.dc_object_mut(handle)?;
        let mut discarded = dc.saved.split_off(index);
        dc.state = discarded.remove(0);
        if previous != next {
            if let Some(previous) = previous {
                self.set_owner(previous, None);
            }
            if let Some(next) = next.filter(|next| !self.is_stock(*next)) {
                self.set_owner(next, Some(handle));
            }
        }
        Some(true)
    }

    /// ビットマップを選んでいる DC を書き換える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ビットマップなら、選んでいる DC を `owner` にする。ビットマップでなければ何もしない @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn set_owner(&mut self, handle: Hgdi, owner: Option<Hgdi>) {
        if let Some(Object::Bitmap(_, slot)) = self.objects.get_mut(&handle) {
            *slot = owner;
        }
    }

    /// ビットマップを選んでいる DC。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: ビットマップでないか、選ばれていなければ `None`
    /// - 後: ビットマップを選んでいる DC @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn owner(&self, handle: Hgdi) -> Option<Hgdi> {
        match self.objects.get(&handle) {
            Some(Object::Bitmap(_, owner)) => *owner,
            Some(Object::Brush(_) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// ブラシを選んでいる DC があるか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ブラシ `handle` を選んでいる DC があるか @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn brush_in_use(&self, handle: Hgdi) -> bool {
        self.objects.values().any(|object| matches!(object, Object::Dc(dc) if dc.state.brush == handle))
    }
}

#[cfg(test)]
mod state_tests;
