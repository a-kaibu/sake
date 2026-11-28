//! GDI: メモリ DC、DIB セクション、ブラシ。関数は [`api`]、画素の規則は [`surface`]。
//!
//! DIB の画素はゲストのメモリにあり、GDI の関数は呼ぶたびにそのメモリを読んで書く。だから
//! ゲストが直に書いた内容は、GdiFlush の有無に関わらず次の GDI の関数から見える (Windows も
//! DIB セクションへの描画を GdiFlush までに必ず終える)。

pub mod api;
mod draw;
pub mod surface;

pub(crate) use draw::fill_rect;

use std::collections::BTreeMap;

use crate::guest::Va;
use crate::win::user::Hwnd;
use surface::{Layout, Quad, Region, Rgb};

/// GDI のオブジェクトのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hgdi(pub u32);

/// 標準のオブジェクトのハンドルの基 (GetStockObject の番号 i は基 + 4 (i + 1))。
const STOCK_BASE: u32 = 0x0090_0000;
/// 作ったオブジェクトの最初のハンドル。
const FIRST_HANDLE: u32 = 0x0100_0004;
/// 標準のブラシ: WHITE_BRUSH・LTGRAY_BRUSH・GRAY_BRUSH・DKGRAY_BRUSH・BLACK_BRUSH の色。
const STOCK_GRAYS: [u8; 5] = [0xFF, 0xC0, 0x80, 0x40, 0x00];
/// NULL_BRUSH の番号。
pub const NULL_BRUSH: u32 = 5;
/// DC の作成時に選ばれている 1×1 の白黒ビットマップの番号 (DEFAULT_BITMAP)。
const DEFAULT_BITMAP: u32 = 21;

/// ブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    /// 一色。
    Solid(Rgb),
    /// 何も塗らない (NULL_BRUSH)。
    Hollow,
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
}

/// DC が描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// メモリ DC が選んでいるビットマップ。
    Bitmap(Hgdi),
    /// ウィンドウのクライアント (GetDC・BeginPaint・WM_ERASEBKGND の DC)。
    Window(Hwnd),
}

/// DC の状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dc {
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
}

impl Dc {
    /// メモリ DC が選んでいるビットマップ。ウィンドウの DC なら `None`。
    #[must_use]
    pub const fn bitmap(&self) -> Option<Hgdi> {
        match self.surface {
            Surface::Bitmap(bitmap) => Some(bitmap),
            Surface::Window(_) => None,
        }
    }

    /// 論理の座標を装置の座標にする: 装置 = 論理 - ウィンドウの原点 + ビューポートの原点。
    #[must_use]
    pub fn device(&self, x: i32, y: i32) -> (i64, i64) {
        let axis = |value: i32, window: i32, viewport: i32| i64::from(value).saturating_sub(i64::from(window)).saturating_add(i64::from(viewport));
        (axis(x, self.window.0, self.viewport.0), axis(y, self.window.1, self.viewport.1))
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
}

/// GDI の全てのオブジェクト。
#[derive(Debug)]
pub struct Gdi {
    objects: BTreeMap<Hgdi, Object>,
    next: u32,
}

impl Default for Gdi {
    fn default() -> Gdi {
        let mut objects = BTreeMap::new();
        for (index, gray) in (0u32..).zip(STOCK_GRAYS) {
            objects.insert(stock(index), Object::Brush(Brush::Solid(Rgb { red: gray, green: gray, blue: gray })));
        }
        objects.insert(stock(NULL_BRUSH), Object::Brush(Brush::Hollow));
        objects.insert(stock(DEFAULT_BITMAP), Object::Bitmap(Bitmap::Default, None));
        Gdi { objects, next: FIRST_HANDLE }
    }
}

/// 標準のオブジェクトの番号のハンドル。
const fn stock(index: u32) -> Hgdi {
    Hgdi(STOCK_BASE.wrapping_add(index.wrapping_add(1).wrapping_mul(4)))
}

impl Gdi {
    /// GetStockObject の番号のハンドル。扱う番号 (ブラシ) でなければ `None`。
    #[must_use]
    pub fn stock(&self, index: u32) -> Option<Hgdi> {
        (index <= NULL_BRUSH).then_some(stock(index))
    }

    /// 標準のオブジェクトか (消せない)。
    #[must_use]
    pub fn is_stock(&self, handle: Hgdi) -> bool {
        (STOCK_BASE..FIRST_HANDLE).contains(&handle.0) && self.objects.contains_key(&handle)
    }

    /// DC が作られたときに選ばれているビットマップ。
    #[must_use]
    pub const fn default_bitmap(&self) -> Hgdi {
        stock(DEFAULT_BITMAP)
    }

    /// 白のブラシ (DC が作られたときに選ばれている)。
    #[must_use]
    pub const fn white_brush(&self) -> Hgdi {
        stock(0)
    }

    /// ウィンドウのクライアントへ描く DC を作る。原点は 0、ブラシは白、描ける範囲は `system`
    /// (クライアントの座標)。番号が尽きたら `None`。
    pub fn window_dc(&mut self, hwnd: Hwnd, system: Region) -> Option<Hgdi> {
        let dc = Dc { surface: Surface::Window(hwnd), brush: self.white_brush(), viewport: (0, 0), window: (0, 0), clip: None, system: Some(system) };
        self.insert(Object::Dc(dc))
    }

    /// ウィンドウの DC の描く先のウィンドウ。メモリ DC か DC でなければ `None`。
    #[must_use]
    pub fn window_of(&self, handle: Hgdi) -> Option<Hwnd> {
        match self.dc(handle)?.surface {
            Surface::Window(hwnd) => Some(hwnd),
            Surface::Bitmap(_) => None,
        }
    }

    /// ウィンドウの DC を全て消す (ウィンドウの破棄)。
    pub fn forget_window(&mut self, hwnd: Hwnd) {
        self.objects.retain(|_, object| !matches!(object, Object::Dc(Dc { surface: Surface::Window(owner), .. }) if *owner == hwnd));
    }

    /// 登録してハンドルを返す。番号が尽きたら `None`。
    pub fn insert(&mut self, object: Object) -> Option<Hgdi> {
        let handle = Hgdi(self.next);
        self.next = self.next.checked_add(4)?;
        self.objects.insert(handle, object);
        Some(handle)
    }

    /// オブジェクト。
    #[must_use]
    pub fn get(&self, handle: Hgdi) -> Option<&Object> {
        self.objects.get(&handle)
    }

    /// オブジェクトを書き換える。
    pub fn get_mut(&mut self, handle: Hgdi) -> Option<&mut Object> {
        self.objects.get_mut(&handle)
    }

    /// 消す。
    pub fn remove(&mut self, handle: Hgdi) -> Option<Object> {
        self.objects.remove(&handle)
    }

    /// DC の状態。
    #[must_use]
    pub fn dc(&self, handle: Hgdi) -> Option<Dc> {
        match self.objects.get(&handle) {
            Some(Object::Dc(dc)) => Some(dc.clone()),
            Some(Object::Bitmap(..) | Object::Brush(_)) | None => None,
        }
    }

    /// DC の状態を書き換える。
    pub fn dc_mut(&mut self, handle: Hgdi) -> Option<&mut Dc> {
        match self.objects.get_mut(&handle) {
            Some(Object::Dc(dc)) => Some(dc),
            Some(Object::Bitmap(..) | Object::Brush(_)) | None => None,
        }
    }

    /// ブラシ。
    #[must_use]
    pub fn brush(&self, handle: Hgdi) -> Option<Brush> {
        match self.objects.get(&handle) {
            Some(Object::Brush(brush)) => Some(*brush),
            Some(Object::Bitmap(..) | Object::Dc(_)) | None => None,
        }
    }

    /// ビットマップ。
    #[must_use]
    pub fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        match self.objects.get(&handle) {
            Some(Object::Bitmap(bitmap, _)) => Some(bitmap),
            Some(Object::Brush(_) | Object::Dc(_)) | None => None,
        }
    }

    /// DC が選んでいる DIB。
    #[must_use]
    pub fn dib_of(&self, dc: &Dc) -> Option<&Dib> {
        match self.bitmap(dc.bitmap()?)? {
            Bitmap::Dib(dib) => Some(dib),
            Bitmap::Default => None,
        }
    }

    /// DIB の色表を書き換える。
    pub fn palette_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<Quad>> {
        match self.objects.get_mut(&handle) {
            Some(Object::Bitmap(Bitmap::Dib(dib), _)) => Some(&mut dib.palette),
            Some(Object::Bitmap(Bitmap::Default, _) | Object::Brush(_) | Object::Dc(_)) | None => None,
        }
    }

    /// ビットマップを選んでいる DC を書き換える。
    pub fn set_owner(&mut self, handle: Hgdi, owner: Option<Hgdi>) {
        if let Some(Object::Bitmap(_, slot)) = self.objects.get_mut(&handle) {
            *slot = owner;
        }
    }

    /// ビットマップを選んでいる DC。
    #[must_use]
    pub fn owner(&self, handle: Hgdi) -> Option<Hgdi> {
        match self.objects.get(&handle) {
            Some(Object::Bitmap(_, owner)) => *owner,
            Some(Object::Brush(_) | Object::Dc(_)) | None => None,
        }
    }

    /// ブラシを選んでいる DC があるか。
    #[must_use]
    pub fn brush_in_use(&self, handle: Hgdi) -> bool {
        self.objects.values().any(|object| matches!(object, Object::Dc(dc) if dc.brush == handle))
    }
}
