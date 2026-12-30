//! DC の属性: 値を覚えて前の値を返すだけの状態 (guest/dcstate.golden・guest/dcattr.golden・guest/gditext.golden)。
//!
//! 欄は閉じていて、変えるのはここの操作だけである。gdi32 の関数は [`calls`]。

pub mod brush_origin;
pub mod calls;
pub mod mapping;
mod table;

pub use table::Dcs;
mod miter;

pub use miter::MiterLimit;

use sake_save::Save;
use sake_winapi::args::FromArg;

use crate::colorref::ColorRef;
use brush_origin::BrushOrigin;

/// OPAQUE。
pub const OPAQUE: u32 = 2;

/// GDI のオブジェクトのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Hgdi(pub u32);

impl FromArg for Hgdi {
    fn from_arg(raw: u32) -> Self {
        Hgdi(raw)
    }
}

sake_winapi::portable_low!(Hgdi);

/// 他の DLL の面の画素を描く先にする、貸したメモリ DC。写せないので、返せるのは一度だけ。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Lent {
    /// DC。
    dc: Hgdi,
    /// 初めに選んだ、面の画素のビットマップ。
    bitmap: Hgdi,
}

impl Lent {
    /// DC `dc` と、それが初めに選んだ面の画素のビットマップ `bitmap`。
    #[must_use]
    pub const fn new(dc: Hgdi, bitmap: Hgdi) -> Self {
        Lent { dc, bitmap }
    }

    /// 貸した DC。
    #[must_use]
    pub const fn dc(&self) -> Hgdi {
        self.dc
    }

    /// 面の画素のビットマップ。
    #[must_use]
    pub const fn bitmap(&self) -> Hgdi {
        self.bitmap
    }

    /// ゲストへ渡すハンドル。
    ///
    /// # 契約
    /// - 後: 貸した DC のハンドル @test(sake::guests dddc::the_default_host_matches_windows)
    #[must_use]
    pub const fn handle(&self) -> u32 {
        self.dc.0
    }
}

/// 値を覚えて前の値を返すだけの属性。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// 背景の色 (SetBkColor)。
    Background,
    /// 背景の形 (SetBkMode)。
    Mode,
    /// 文字の色 (SetTextColor)。
    Text,
    /// 伸縮の形 (SetStretchBltMode)。
    Stretch,
    /// 多角形の塗りの形 (SetPolyFillMode)。
    Polyfill,
    /// ペンの混ぜ方 (SetROP2)。
    Rop2,
    /// 文字の揃え (SetTextAlign)。
    Align,
    /// DC_BRUSH の色 (SetDCBrushColor)。
    BrushColor,
    /// DC_PEN の色 (SetDCPenColor)。
    PenColor,
    /// 向き (SetLayout)。
    Layout,
}

/// DC の属性。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Attributes {
    background: ColorRef,
    mode: u32,
    text: ColorRef,
    brush_origin: BrushOrigin,
    stretch: u32,
    polyfill: u32,
    rop2: u32,
    align: u32,
    extra: i32,
    arc_direction: u32,
    brush_color: ColorRef,
    pen_color: ColorRef,
    layout: u32,
    icm: u32,
    miter: MiterLimit,
    color_space: Hgdi,
}

impl Attributes {
    /// 作ったときの属性。`color_space` は標準の色空間。背景は白の OPAQUE (2)、文字は黒、伸縮は BLACKONWHITE (1)、塗りは ALTERNATE (1)、
    /// 混ぜ方は R2_COPYPEN (13)、円弧は反時計回り (1)、DC_BRUSH は白、DC_PEN は黒、色の管理は ICM_OFF (1)。
    #[must_use]
    pub const fn new(color_space: Hgdi) -> Self {
        Self {
            background: ColorRef::new(0x00FF_FFFF),
            mode: 2,
            text: ColorRef::new(0),
            brush_origin: BrushOrigin::INITIAL,
            stretch: 1,
            polyfill: 1,
            rop2: 13,
            align: 0,
            extra: 0,
            arc_direction: 1,
            brush_color: ColorRef::new(0x00FF_FFFF),
            pen_color: ColorRef::new(0),
            layout: 0,
            icm: 1,
            miter: MiterLimit::INITIAL,
            color_space,
        }
    }

    /// 属性 `which` の値。
    #[must_use]
    pub const fn word(&self, which: Value) -> u32 {
        match which {
            Value::Background => self.background.word(),
            Value::Mode => self.mode,
            Value::Text => self.text.word(),
            Value::Stretch => self.stretch,
            Value::Polyfill => self.polyfill,
            Value::Rop2 => self.rop2,
            Value::Align => self.align,
            Value::BrushColor => self.brush_color.word(),
            Value::PenColor => self.pen_color.word(),
            Value::Layout => self.layout,
        }
    }

    /// 属性 `which` を (確かめずに) `value` にして、前の値を返す。
    pub const fn replace(&mut self, which: Value, value: u32) -> u32 {
        match which {
            Value::Background => core::mem::replace(self.background.word_mut(), value),
            Value::Mode => core::mem::replace(&mut self.mode, value),
            Value::Text => core::mem::replace(self.text.word_mut(), value),
            Value::Stretch => core::mem::replace(&mut self.stretch, value),
            Value::Polyfill => core::mem::replace(&mut self.polyfill, value),
            Value::Rop2 => core::mem::replace(&mut self.rop2, value),
            Value::Align => core::mem::replace(&mut self.align, value),
            Value::BrushColor => core::mem::replace(self.brush_color.word_mut(), value),
            Value::PenColor => core::mem::replace(self.pen_color.word_mut(), value),
            Value::Layout => core::mem::replace(&mut self.layout, value),
        }
    }

    /// 背景の色。
    #[must_use]
    pub const fn background(&self) -> ColorRef {
        self.background
    }

    /// 背景の形。
    #[must_use]
    pub const fn mode(&self) -> u32 {
        self.mode
    }

    /// 文字の色。
    #[must_use]
    pub const fn text(&self) -> ColorRef {
        self.text
    }

    /// 伸縮の形。
    #[must_use]
    pub const fn stretch(&self) -> u32 {
        self.stretch
    }

    /// 多角形の塗りの形。
    #[must_use]
    pub const fn polyfill(&self) -> u32 {
        self.polyfill
    }

    /// ペンの混ぜ方。
    #[must_use]
    pub const fn rop2(&self) -> u32 {
        self.rop2
    }

    /// 文字の揃え。
    #[must_use]
    pub const fn align(&self) -> u32 {
        self.align
    }

    /// 文字の間隔。
    #[must_use]
    pub const fn extra(&self) -> i32 {
        self.extra
    }

    /// 文字の間隔を替えて前の間隔を返す。
    pub const fn set_extra(&mut self, extra: i32) -> i32 {
        core::mem::replace(&mut self.extra, extra)
    }

    /// 円弧の向き (1 が反時計回り、2 が時計回り)。
    #[must_use]
    pub const fn arc_direction(&self) -> u32 {
        self.arc_direction
    }

    /// 円弧の向きを替えて前の向きを返す。1 と 2 以外は `None` で変えない。
    pub const fn set_arc_direction(&mut self, direction: u32) -> Option<u32> {
        match direction {
            1 | 2 => Some(core::mem::replace(&mut self.arc_direction, direction)),
            _ => None,
        }
    }

    /// DC_BRUSH の色。
    #[must_use]
    pub const fn brush_color(&self) -> ColorRef {
        self.brush_color
    }

    /// DC_PEN の色。
    #[must_use]
    pub const fn pen_color(&self) -> ColorRef {
        self.pen_color
    }

    /// 向き。
    #[must_use]
    pub const fn layout(&self) -> u32 {
        self.layout
    }

    /// 色の管理の状態。
    #[must_use]
    pub const fn icm(&self) -> u32 {
        self.icm
    }

    /// 色の管理の状態を替える。
    pub const fn set_icm(&mut self, icm: u32) {
        self.icm = icm;
    }

    /// 留め継ぎの長さの限り。
    #[must_use]
    pub const fn miter(&self) -> MiterLimit {
        self.miter
    }

    /// 留め継ぎの長さの限りを替える。
    pub const fn set_miter(&mut self, miter: MiterLimit) {
        self.miter = miter;
    }

    /// 選んでいる色空間。
    #[must_use]
    pub const fn color_space(&self) -> Hgdi {
        self.color_space
    }

    /// 色空間を替えて前の色空間を返す。
    pub const fn set_color_space(&mut self, space: Hgdi) -> Hgdi {
        core::mem::replace(&mut self.color_space, space)
    }

    /// ブラシの原点。
    #[must_use]
    pub const fn brush_origin(&self) -> BrushOrigin {
        self.brush_origin
    }

    /// ブラシの原点を `point` に置く ([`BrushOrigin::placed`])。
    pub const fn place_brush(&mut self, point: [i32; 2]) {
        self.brush_origin = self.brush_origin.placed(point);
    }

    /// DC へ別のビットマップを選んだ ([`BrushOrigin::reselected`])。
    pub const fn reselect_brush(&mut self) {
        self.brush_origin = self.brush_origin.reselected();
    }

    /// 保存した状態から戻した ([`BrushOrigin::restored`])。
    pub const fn restore_brush(&mut self) {
        self.brush_origin = self.brush_origin.restored();
    }

    /// 模様を並べる原点を装置の座標で `by` ずらす ([`BrushOrigin::displaced`])。
    pub const fn displace_brush(&mut self, by: [i32; 2]) {
        self.brush_origin = self.brush_origin.displaced(by);
    }
}
