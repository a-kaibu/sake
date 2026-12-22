//! GDI: メモリ DC、DIB セクション、ブラシ。関数は [`api`]、画素の規則は [`surface`]。
//!
//! DIB の画素はゲストのメモリにあり、GDI の関数は呼ぶたびにそのメモリを読んで書く。だから
//! ゲストが直に書いた内容は、GdiFlush の有無に関わらず次の GDI の関数から見える (Windows も
//! DIB セクションへの描画を GdiFlush までに必ず終える)。

pub mod cases;
pub mod colorref;
pub mod api;
mod arc;
mod dc;
pub mod display;
pub mod blend;
pub(crate) mod attrs;
pub mod device;
pub(crate) mod control;
pub(in crate::win) mod draw;
pub(crate) use self::draw::{ClassBrush, erase_background};
pub mod object;
pub(in crate::win) mod packed;
pub mod palette;
pub mod pen;
pub mod regions;
pub mod surface;
pub(crate) mod text;
pub(crate) mod wide;
pub(in crate::win) mod look;
mod needs;

pub(crate) use self::draw::{fill_rect, frame_rect, invert_rect};
pub(crate) use self::draw::draw_bitmap;

use crate::win::gdi32::colorref::ColorRef;
use std::collections::{BTreeMap, BTreeSet};

use kome::ThreadId;

use crate::guest::Va;
use crate::win::user32::Hwnd;
use self::text::font::Font;
use self::pen::Pen;
use self::surface::{Layout, Quad, Region, Rgb};

include!(concat!(env!("OUT_DIR"), "/stock_table.rs"));

/// GDI のオブジェクトのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hgdi(pub u32);

/// 標準のオブジェクトのハンドルの基 (GetStockObject の番号 i は基 + 4 (i + 1))。
const STOCK_BASE: u32 = 0x0090_0000;
/// システムの色のブラシのハンドルの基 (色の番号 i は基 + 4 i)。
const SYSTEM_BRUSH_BASE: u32 = 0x0091_0000;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    /// 一色。
    Solid(ColorRef),
    /// 何も塗らない (NULL_BRUSH)。
    Hollow,
    /// 網かけ (CreateHatchBrush)。形は 0..=5 (HS_HORIZONTAL..HS_DIAGCROSS)。
    Hatch(ColorRef, u32),
    /// ビットマップの模様 (CreateDIBPatternBrushPt): 作ったときに写した上から下の行順の 8x8 の色。
    Dib([Rgb; 64]),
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

/// 他の DLL の面の画素を描く先にする、貸したメモリ DC ([`Gdi::lend`])。写せないので、返せるのは一度だけ。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Lent {
    /// DC。
    dc: Hgdi,
    /// 初めに選んだ、面の画素のビットマップ。
    bitmap: Hgdi,
}

impl Lent {
    /// ゲストへ渡すハンドル。
    ///
    /// # 契約
    /// - 後: 貸した DC のハンドル @test(sake::guests dddc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (返すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(crate) const fn handle(&self) -> u32 {
        self.dc.0
    }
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
    /// Windows の絵 (システムのカーソル) の色の面の写し。絵は Windows のもので、大きさだけを持つ。
    /// 画素に触れる関数は、この形を必ず見分けて止まる。
    Artwork(Artwork),
}

/// Windows の絵の写しの、画面と同じ 32 ビットのビットマップの大きさ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Artwork {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
}

impl Bitmap {
    /// 幅と高さ (画素)。
    ///
    /// # 契約
    /// - 後: 既定のビットマップは 1×1、DIB セクションは並びの幅と高さ、装置のビットマップは作った幅と高さ @test(sake::guests dialog::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさは作ったときに確かめた値を写すだけ
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> (u32, u32))]
    pub const fn size(&self) -> (u32, u32) {
        match self {
            Self::Default => (1, 1),
            Self::Dib(dib) => (dib.layout.width(), dib.layout.height()),
            Self::Device(device) => (device.width, device.height),
            Self::Artwork(artwork) => (artwork.width, artwork.height),
        }
    }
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
    /// 画素の上の 8 ビット。
    pub spare: Spare,
}

/// 装置のビットマップの画素の、色に使わない上の 8 ビット。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spare {
    /// 全て 0。
    Zero,
    /// 32 ビットの BI_RGB の画素から読んだもの (LoadBitmapA と ImageList_Read)。残したビットマップへの描画は
    /// 上の 8 ビットの扱いを測っていないので断る。
    Kept(Vec<u8>),
    /// WHITENESS で塗ったことのあるビットマップの画素ごとの値。`None` は、塗った後に値を測っていない描画で書いた画素。
    Painted(Vec<Option<u8>>),
}

impl Device {
    /// 画素の範囲 `range` を WHITENESS (`top` が 0xFF) か BLACKNESS (`top` が 0) で塗ったときの上の 8 ビットを覚える。
    ///
    /// Windows 実機 (guest/compatbits.golden の white と black): 塗った画素の 32 ビットは 0xFFFFFFFF と 0x00000000。
    ///
    /// # 契約
    /// - 後: 32 ビットの形式で `top` が 0 でないか塗ったことがあれば、範囲の画素の値が `top` @test(sake::guests compatbits::the_default_host_matches_windows) @kani(gdi_spare_painted)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 範囲はどの値でも (ビットマップの外は書かない)
    #[flux_rs::spec(fn(&mut Self, core::ops::Range<usize>, u8))]
    fn paint_spare(&mut self, range: core::ops::Range<usize>, top: u8) {
        if self.format == Format::Mono {
            return;
        }
        if self.spare == Spare::Zero && top != 0 {
            self.spare = Spare::Painted(vec![Some(0); self.pixels.len()]);
        }
        self.set_spare(range, Some(top));
    }

    /// 画素の範囲 `range` を、上の 8 ビットの値を測っていない描画で書いたことを覚える。
    ///
    /// # 契約
    /// - 後: 塗ったことのあるビットマップなら範囲の画素の値は分からない。他は変えない @kani(gdi_spare_painted)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 範囲はどの値でも (ビットマップの外は書かない)
    #[flux_rs::spec(fn(&mut Self, core::ops::Range<usize>))]
    fn forget_spare(&mut self, range: core::ops::Range<usize>) {
        self.set_spare(range, None);
    }

    /// 塗ったことのあるビットマップの画素の範囲 `range` の値を `value` にする。
    ///
    /// # 契約
    /// - 後: `Painted` なら範囲の画素の値が `value`。他は変えない @kani(gdi_spare_painted)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 範囲はどの値でも (ビットマップの外は書かない)
    #[flux_rs::spec(fn(&mut Self, core::ops::Range<usize>, Option<u8>))]
    fn set_spare(&mut self, range: core::ops::Range<usize>, value: Option<u8>) {
        if let Spare::Painted(tops) = &mut self.spare
            && let Some(slots) = tops.get_mut(range)
        {
            slots.fill(value);
        }
    }

    /// `index` 番目の画素の上の 8 ビット。
    ///
    /// # 契約
    /// - 拒む: 塗った後に値を測っていない描画で書いた画素なら `None`
    /// - 後: 残した値か塗った値。他は 0 @test(sake::guests loadbitmap::the_default_host_matches_windows) @kani(gdi_spare_painted)
    ///
    /// 篩型で絞らない: 番号はどの値でも (ビットマップの外は 0)
    #[flux_rs::spec(fn(&Self, usize) -> Option<u8>)]
    fn spare_of(&self, index: usize) -> Option<u8> {
        match &self.spare {
            Spare::Zero => Some(0),
            Spare::Kept(tops) => Some(tops.get(index).copied().unwrap_or(0)),
            Spare::Painted(tops) => tops.get(index).copied().unwrap_or(Some(0)),
        }
    }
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

/// SaveDC が保存する DC の状態。
#[derive(Debug, PartialEq, Eq)]
pub struct DcState {
    /// 描く先。
    surface: Surface,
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
}

/// DC の属性 (guest/dcstate.golden: 作ったときは背景が白で OPAQUE、文字が黒、原点と位置が 0)。値は確かめずに覚える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attributes {
    /// 背景の色 (SetBkColor の値そのまま)。
    pub background: ColorRef,
    /// 背景の形 (SetBkMode の値そのまま)。
    pub mode: u32,
    /// 文字の色 (SetTextColor の値そのまま)。
    pub text: ColorRef,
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
    pub const INITIAL: Attributes = Attributes { background: ColorRef(0x00FF_FFFF), mode: OPAQUE, text: ColorRef(0), brush_origin: [0, 0], position: [0, 0], stretch: 1, polyfill: 1, rop2: 13, dash: 0, align: 0, extra: 0, arc_direction: 1 };
}

/// 導いた `Clone` (組の欄 `(i32, i32)` の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for DcState {
    fn clone(&self) -> DcState {
        DcState { surface: self.surface, brush: self.brush, viewport: self.viewport, window: self.window, clip: self.clip.clone(), system: self.system.clone(), palette: self.palette, pen: self.pen, attributes: self.attributes, font: self.font }
    }
}

impl DcState {
    /// 領域を除いた現在の状態。描画の間に持つ写しでは、clip は描画先の `Target` が重ねたものを持つ。
    ///
    /// # 契約
    /// - 後: 領域以外は同じで、アプリとシステムの clip は `None` @test(the_gdi_scenario_matches_windows)
    /// - 変える: なし
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn without_clips(&self) -> Self {
        DcState { surface: self.surface, brush: self.brush, viewport: self.viewport, window: self.window, clip: None, system: None, palette: self.palette, pen: self.pen, attributes: self.attributes, font: self.font }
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
            Surface::Window(_) | Surface::Screen => None,
        }
    }

    /// 論理の座標を装置の座標にする: 装置 = 論理 - ウィンドウの原点 + ビューポートの原点。
    ///
    /// # 契約
    /// - 後: 装置の座標 = 論理 - ウィンドウの原点 + ビューポートの原点 (あふれは飽和) @test(the_gdi_scenario_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, i32, i32) -> (i64, i64))]
    pub fn device(&self, x: i32, y: i32) -> (i64, i64) {
        let axis = |value: i32, window: i32, viewport: i32| i64::from(value).saturating_sub(i64::from(window)).saturating_add(i64::from(viewport));
        (axis(x, self.window.0, self.viewport.0), axis(y, self.window.1, self.viewport.1))
    }

    /// ゲストの語の組 (論理の x, y) の列をそれぞれ装置の座標にする ([`DcState::device`])。
    ///
    /// # 契約
    /// - 後: i 番目は `points[i]` を符号つきにして写した装置の座標 @test(the_gdi_scenario_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, [(u32, u32); N]) -> [(i64, i64); N])]
    pub fn devices<const N: usize>(&self, points: [(u32, u32); N]) -> [(i64, i64); N] {
        points.map(|(x, y)| self.device(x.cast_signed(), y.cast_signed()))
    }
}

/// DC。現在の状態に加えて、SaveDC で積んだ状態をその DC 自身が持つ。
///
/// 積み場は DC の状態ではないので、SaveDC の写しには入らない。DC を消せば積み場も
/// そのオブジェクトと一緒に消える。
#[derive(Debug, PartialEq, Eq)]
pub struct Dc {
    /// 現在の状態。
    state: DcState,
    /// SaveDC で積んだ状態 (深さは 1 始まりで、積んだ数)。RestoreDC で戻すと、戻した深さとその上は捨てる。
    saved: Vec<DcState>,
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

/// ペンかフォントが消されたか。
///
/// DC に選んだまま DeleteObject したペンは、Windows では TRUE を返した後もペンのまま残り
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
    pub(crate) fonts_walking: BTreeMap<ThreadId, Vec<text::fontlist::FontWalk>>,
    /// DeleteDC で消したメモリ DC のハンドル (ハンドルは使い回さない。SelectObject は ERROR_INVALID_PARAMETER で断る)。
    dead_dcs: BTreeSet<Hgdi>,
    /// CreateDCA で作った表示の装置の DC の段階 (消した後も覚える)。
    displays: BTreeMap<Hgdi, display::Display>,
    /// AddFontMemResourceEx・AddFontResourceEx で登録したフォント (登録の順)。同じフォントを重ねて登録できる (登録の数だけ外す)。
    pub(crate) memfonts: Vec<text::font::Registered>,
    /// 登録の番号の次の値 (1 始まりで減らない。メモリのフォントはこれをハンドルにする)。
    pub(crate) next_memfont: u32,
    /// 読み込み中のファイルのフォントの登録 (要求の番号ごと、[`crate::win::Whole::FontFile`])。
    pub(crate) font_reads: BTreeMap<kome::IoId, text::fontfile::FontRead>,
    /// 機械のフォントのファイル (プロセスの初めに [`text::system::load`] で読む。システムのフォントを名前で選ぶ)。
    pub(crate) system: Vec<text::sysface::FontFile>,
    /// 書体の列挙が一覧に出す書体。
    pub(crate) font_list: crate::run::FontList,
}

impl Default for Gdi {
    fn default() -> Gdi {
        // 大きな Object を並べ直すための中間配列を作らず、順に登録する。
        let mut objects = BTreeMap::new();
        for (index, object) in stock_objects() {
            objects.insert(stock(index), object);
        }
        Gdi { objects, next: FIRST_HANDLE, fonts_walking: BTreeMap::new(), dead_dcs: BTreeSet::new(), displays: BTreeMap::new(), memfonts: Vec::new(), next_memfont: 1, font_reads: BTreeMap::new(), system: Vec::new(), font_list: crate::run::FontList::default() }
    }
}

/// 標準のオブジェクトの番号のハンドル。
///
/// # 契約
/// - 後: 標準のオブジェクトの番号 `index` のハンドル
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> Hgdi)]
const fn stock(index: u32) -> Hgdi {
    Hgdi(STOCK_BASE.wrapping_add(index.wrapping_add(1).wrapping_mul(4)))
}

/// システムの色 `index` の消えないブラシのハンドル。
///
/// # 契約
/// - 後: 標準のオブジェクトのハンドルの範囲の中の、番号ごとに違うハンドル @kani(gdi_system_brush_handles)
///
/// 篩型で絞らない: 番号はどの値でも (証明 gdi_system_brush_handles が範囲を確かめる)
#[flux_rs::spec(fn(u8) -> Hgdi)]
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
    #[flux_rs::spec(fn(&Self, u32) -> Option<Hgdi>)]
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
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    pub fn absent_stock(&self, index: u32) -> bool {
        ABSENT_STOCK.contains(&index)
    }

    /// メモリ DC を消し、そのハンドルを消した DC として覚える。
    ///
    /// # 契約
    /// - 後: `handle` のオブジェクトを除き、消した DC のハンドルに加える @test(sake::guests fontselect::the_default_host_matches_windows)
    /// - 変える: self.objects, self.dead_dcs
    pub fn retire_dc(&mut self, handle: Hgdi) {
        if let Some(Object::Dc(dc)) = self.objects.remove(&handle) {
            for bitmap in dc.states().filter_map(DcState::bitmap) {
                self.set_owner(bitmap, None);
            }
        }
        self.dead_dcs.insert(handle);
    }

    /// DeleteDC で消した DC のハンドルか。
    ///
    /// # 契約
    /// - 後: `retire_dc` で消した DC のハンドルなら `true` @test(sake::guests fontselect::the_default_host_matches_windows)
    #[must_use]
    pub fn is_dead_dc(&self, handle: Hgdi) -> bool {
        self.dead_dcs.contains(&handle)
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
        matches!(self.get(handle), Some(Object::Pen(..))) && self.selected(handle, |state| state.pen)
    }

    /// ペンかフォントを、消したものにする (ハンドルは残る)。
    ///
    /// # 契約
    /// - 後: ペンかフォントなら、消したもの (Life::Deleted) にする。他は何もしない @test(the_stock_scenario_translated_matches_windows) @test(sake::guests fontselect::the_default_host_matches_windows)
    /// - 変える: self.objects
    pub fn keep_deleted(&mut self, handle: Hgdi) {
        if let Some(Object::Pen(_, life) | Object::Font(_, life)) = self.objects.get_mut(&handle) {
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

    /// 論理パレットの項目。パレットでなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 論理パレットでなければ `None`
    /// - 後: `handle` が論理パレットならその項目 @test(the_palette_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, Hgdi) -> Option<&[u32]>)]
    pub fn palette(&self, handle: Hgdi) -> Option<&[u32]> {
        match self.objects.get(&handle) {
            Some(Object::Palette(entries)) => Some(entries),
            Some(Object::Dc(_) | Object::Bitmap(..) | Object::Brush(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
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
    /// - 変える: self.next, self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn window_dc(&mut self, hwnd: Hwnd, system: Option<Region>) -> Option<Hgdi> {
        let dc = self.new_dc(Surface::Window(hwnd), system);
        self.insert(Object::Dc(dc))
    }

    /// 画面の DC を作る (GetDC(NULL))。原点は 0、ブラシは白。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: DC のビットマップが選べないか番号が尽きたら `None` で何も変えない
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
    /// - 後: 描く先 `surface`、システムの領域 `system` の作ったときの DC @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub const fn new_dc(&self, surface: Surface, system: Option<Region>) -> Dc {
        Dc { state: DcState { surface, brush: self.white_brush(), viewport: (0, 0), window: (0, 0), clip: None, system, palette: Gdi::default_palette(), pen: self.black_pen(), attributes: Attributes::INITIAL, font: stock(SYSTEM_FONT) }, saved: Vec::new() }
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
    pub(crate) fn lend(&mut self, dib: Dib) -> Option<Lent> {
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
    pub(crate) fn take_back(&mut self, lent: &Lent) {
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
            Surface::Window(hwnd) => Some(hwnd),
            Surface::Bitmap(_) | Surface::Screen => None,
        }
    }

    /// ウィンドウの DC の描く先と描ける範囲を替える。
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
        Some(())
    }

    /// 登録してハンドルを返す。番号が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: DC のビットマップが選べないか番号が尽きたら `None` で何も変えない
    /// - 後: 次の番号で登録し、そのハンドルを返す (番号は 4 ずつ増える) @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.next, self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn insert(&mut self, object: Object) -> Option<Hgdi> {
        let handle = Hgdi(self.next);
        let next = self.next.checked_add(4)?;
        if let Object::Dc(dc) = &object && let Some(bitmap) = dc.state.bitmap() {
            if !self.available_bitmap(bitmap, handle) {
                return None;
            }
            self.set_owner(bitmap, Some(handle));
        }
        self.next = next;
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
    /// - 変える: self.objects
    /// - 失敗: 何も変えない @test(the_gdi_scenario_matches_windows)
    pub fn remove(&mut self, handle: Hgdi) -> Option<Object> {
        self.objects.remove(&handle)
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
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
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
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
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
            Some(Object::Bitmap(..) | Object::Brush(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
        }
    }

    /// ブラシ。
    ///
    /// # 契約
    /// - 拒む: ブラシでなければ `None`
    /// - 後: ブラシ @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn brush(&self, handle: Hgdi) -> Option<Brush> {
        match self.objects.get(&handle) {
            Some(Object::Brush(brush)) => Some(*brush),
            Some(Object::Bitmap(..) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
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
    pub fn region(&self, handle: Hgdi) -> Option<&Region> {
        match self.objects.get(&handle) {
            Some(Object::Region(region)) => Some(region),
            _ => None,
        }
    }

    /// ハンドルのペン。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: ペンなら中身。違うものか無ければ `None` @test(sake::guests gdiline::the_default_host_matches_windows)
    #[must_use]
    pub fn pen(&self, handle: Hgdi) -> Option<Pen> {
        match self.objects.get(&handle) {
            Some(Object::Pen(pen, _)) => Some(*pen),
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
            Some(Object::Brush(_) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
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
            Some(Object::Bitmap(Bitmap::Default | Bitmap::Dib(_) | Bitmap::Artwork(_), _) | Object::Brush(_) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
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

    /// DIB の色表を書き換える。
    ///
    /// # 契約
    /// - 拒む: DIB でなければ `None`
    /// - 後: 書き換えられる DIB の色表を貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn palette_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<Quad>> {
        match self.objects.get_mut(&handle) {
            Some(Object::Bitmap(Bitmap::Dib(dib), _)) => Some(&mut dib.palette),
            Some(Object::Bitmap(Bitmap::Default | Bitmap::Device(_) | Bitmap::Artwork(_), _) | Object::Brush(_) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace | Object::Region(_)) | None => None,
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

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod state_tests;

impl crate::win::ctx::DllState for Gdi {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.gdi32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.gdi32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Gdi32`] の [`crate::win::api::Dll::tables`])。win/gdi32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 17] = [
    &api::APIS,
    &attrs::APIS,
    &device::APIS,
    &device::create::APIS,
    &display::APIS,
    &object::APIS,
    &palette::APIS,
    &pen::APIS,
    &regions::APIS,
    &text::APIS,
    &text::draw::APIS,
    &text::font::APIS,
    &text::outline::APIS,
    &text::fontlist::APIS,
    &text::outlinetm::APIS,
    &text::glyphform::APIS,
    &text::fontfile::APIS,
];

impl crate::win::ctx::SetsLastError for Gdi {}
