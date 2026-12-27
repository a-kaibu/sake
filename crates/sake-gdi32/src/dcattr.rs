//! DC の残りの属性 (gdi32 の `SetDCBrushColor`・`GetDCBrushColor`・`SetDCPenColor`・`GetDCPenColor`・`SetLayout`・`GetLayout`・
//! `SetICMMode`・`GetDCOrgEx`)、スレッドの束ねる数 (`GdiSetBatchLimit`・`GdiGetBatchLimit`)、ビットマップの覚え書きの大きさ
//! (`SetBitmapDimensionEx`・`GetBitmapDimensionEx`)。
//!
//! 全て Windows 実機 (guest/dcattr.golden と guest/gdifault.golden) で測った。
//! - 色と向き: 値を確かめずに覚えて前の値を返す。SaveDC で一緒に積む。NULL・消した DC・DC でないハンドルは
//!   ERROR_INVALID_PARAMETER で 0xFFFFFFFF (SetLayout の NULL だけは ERROR_INVALID_HANDLE)。
//! - DC_BRUSH と DC_PEN は、選んだときでなく描くときの DC の色で描く。色の読み方は [`super::colorref::ColorRef::color`]。
//! - 束ねる数: 初めは 20。1 から 20 はその数、0 は 20 にして前の数を返す。20 より大きければ変えずに 0。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake::win::state;
use sake::win::args::{Color, Extent, Hbitmap, Hdc, Number};
use crate::windowed::Pane;
use super::colorspace::Transform;
use super::pen::Pen;
use super::{Attributes, Brush, DcState, Gdi, Hgdi, Object, Surface, stock};
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::Reply;

/// DC の残りの属性の関数。
pub static APIS: [Api; 12] = [
    api!(Gdi32, "SetDCBrushColor", portable set_dc_brush_color),
    api!(Gdi32, "GetDCBrushColor", get_dc_brush_color),
    api!(Gdi32, "SetDCPenColor", set_dc_pen_color),
    api!(Gdi32, "GetDCPenColor", get_dc_pen_color),
    api!(Gdi32, "SetLayout", set_layout),
    api!(Gdi32, "GetLayout", get_layout),
    api!(Gdi32, "SetICMMode", set_icm_mode),
    api!(Gdi32, "GetDCOrgEx", get_dc_org_ex),
    api!(Gdi32, "GdiSetBatchLimit", gdi_set_batch_limit),
    api!(Gdi32, "GdiGetBatchLimit", gdi_get_batch_limit),
    api!(Gdi32, "SetBitmapDimensionEx", set_bitmap_dimension_ex),
    api!(Gdi32, "GetBitmapDimensionEx", get_bitmap_dimension_ex),
];

/// 失敗の値 (CLR_INVALID と GDI_ERROR)。
const INVALID: u32 = 0xFFFF_FFFF;
/// DC_BRUSH の番号。
const DC_BRUSH: u32 = 18;
/// DC_PEN の番号。
const DC_PEN: u32 = 19;
/// 既定の色空間の番号。
const COLOR_SPACE: u32 = 20;
/// 束ねる数の初めの値と上限。
const BATCH: u32 = 20;
/// LAYOUT_BITMAPORIENTATIONPRESERVED (LAYOUT_RTL の無いときは何も変えない)。
const KEEP_BITMAPS: u32 = 8;
/// ICM_OFF・ICM_ON・ICM_QUERY・ICM_DONE_OUTSIDEDC。
pub(super) const ICM_OFF: u32 = 1;
pub(super) const ICM_ON: u32 = 2;
const ICM_QUERY: u32 = 3;
const ICM_OUTSIDE: u32 = 4;

/// DC が作られたときに選ばれている色空間。
pub(super) const fn default_color_space() -> Hgdi {
    stock(COLOR_SPACE)
}

/// DC の状態が、画素への効き目を測っていない描画の設定か。
///
/// # 契約
/// - 拒む: なし
/// - 後: LAYOUT_BITMAPORIENTATIONPRESERVED 以外の向きのビットがあれば `MirroredLayout`、色の管理が ON で標準でない色空間なら `ManagedColors`、他は `None` @kani(gdi_undrawable)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub(super) fn undrawable(dc: &DcState) -> Option<Gdi32Case> {
    let attributes = &dc.attributes;
    if attributes.layout & !KEEP_BITMAPS != 0 {
        return Some(Gdi32Case::MirroredLayout);
    }
    (attributes.icm == ICM_ON && attributes.color_space.0 != default_color_space().0).then_some(Gdi32Case::ManagedColors)
}

impl Gdi {
    /// ブラシの中身。選んだブラシを読む口は [`Gdi::brush_on`] だけなので、このファイルの外からは呼べない。
    ///
    /// # 契約
    /// - 拒む: ブラシでなければ `None`
    /// - 後: ブラシ @test(the_gdi_scenario_matches_windows)
    fn brush(&self, handle: Hgdi) -> Option<Brush> {
        match self.objects.get(&handle) {
            Some(Object::Brush(brush)) => Some(*brush),
            _ => None,
        }
    }

    /// ハンドルのペンの中身。選んだペンを読む口は [`Gdi::pen_on`] だけなので、このファイルの外からは呼べない。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: ペンなら中身。違うものか無ければ `None` @test(sake::guests gdiline::the_default_host_matches_windows)
    fn pen(&self, handle: Hgdi) -> Option<Pen> {
        match self.objects.get(&handle) {
            Some(Object::Pen(pen)) => Some(*pen),
            _ => None,
        }
    }

    /// DC の状態 `dc` で描くときのブラシ `handle`。DC_BRUSH は DC のブラシの色の単色。
    ///
    /// # 契約
    /// - 拒む: ブラシでなければ `None`
    /// - 後: DC_BRUSH なら `dc` のブラシの色の単色、他のブラシはそのまま @test(sake::guests dcattr::the_default_host_matches_windows)
    pub(super) fn brush_on(&self, dc: &DcState, handle: Hgdi) -> Option<Brush> {
        if handle == stock(DC_BRUSH) {
            return Some(Brush::Solid(dc.attributes.brush_color));
        }
        self.brush(handle)
    }

    /// 赤・緑・青の印の色の、単色のブラシ `handle` の色。
    ///
    /// # 契約
    /// - 拒む: ブラシでないか単色でないか、番号の色か、DC ごとに色の変わる DC_BRUSH なら `None`
    /// - 後: ブラシの色 @test(sake::wizard wizpaint_matches_japanese_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Gdi, Hgdi) -> Option<super::surface::Rgb>)]
    #[must_use]
    pub fn plain_brush(&self, handle: Hgdi) -> Option<super::surface::Rgb> {
        match self.brush(handle) {
            Some(Brush::Solid(color)) if handle != stock(DC_BRUSH) => color.plain(),
            Some(_) | None => None,
        }
    }

    /// 色空間 `space` を選んでいる DC `dc` を ON にするときの様子。
    ///
    /// # 契約
    /// - 後: DIB セクションを選んでいれば `Section`、一度 ON にできていれば `Before`、他は色空間の変換の作り方 @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests colorspw::the_default_host_matches_windows)
    /// - 変える: なし
    fn managed_on(&self, dc: Hgdi, space: Hgdi) -> Managed {
        if self.dc_ref(dc).and_then(|state| self.dib_of(state)).is_some() {
            return Managed::Section;
        }
        if self.managed.contains(&dc) {
            return Managed::Before;
        }
        // 選んでいる間は消せないので、色空間は在る (guest/colorsp.golden の held.*)。
        Managed::First(self.color_space(space).map(|found| found.transform(space == default_color_space())).absent(Absent::NotFound, Transform::Unmeasured))
    }

    /// DC の状態 `dc` で描くときの、選んでいるペン。DC_PEN は DC のペンの色。
    ///
    /// # 契約
    /// - 拒む: ペンが無ければ `None`
    /// - 後: DC_PEN なら `dc` のペンの色のペン、他のペンはそのまま @test(sake::guests dcattr::the_default_host_matches_windows)
    pub(super) fn pen_on(&self, dc: &DcState) -> Option<Pen> {
        let mut pen = self.pen(dc.pen.handle())?;
        if dc.pen.handle() == stock(DC_PEN) {
            pen.color = dc.attributes.pen_color;
        }
        Some(pen)
    }
}

/// 覚えるだけの属性。
#[derive(Clone, Copy, Debug)]
pub(super) enum Kept {
    Brush,
    Pen,
    Layout,
    /// 色空間のハンドル。
    Space,
}

impl Attributes {
    /// 属性 `which` を `value` にして、前の値を返す。
    ///
    /// # 契約
    /// - 後: `which` だけが `value` になり、答えは前の値 @kani(gdi_kept_attributes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はどれでも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Kept, u32) -> u32)]
    pub(super) const fn keep(&mut self, which: Kept, value: u32) -> u32 {
        let slot = match which {
            Kept::Brush => self.brush_color.word_mut(),
            Kept::Pen => self.pen_color.word_mut(),
            Kept::Layout => &mut self.layout,
            Kept::Space => &mut self.color_space.0,
        };
        std::mem::replace(slot, value)
    }

    /// 属性 `which` の値。
    ///
    /// # 契約
    /// - 後: 最後に覚えた値 @kani(gdi_kept_attributes)
    ///
    /// 篩型で絞らない: 属性はどれでも (読むだけ)
    pub(super) const fn kept(&self, which: Kept) -> u32 {
        match which {
            Kept::Brush => self.brush_color.word(),
            Kept::Pen => self.pen_color.word(),
            Kept::Layout => self.layout,
            Kept::Space => self.color_space.0,
        }
    }
}

/// 属性 `which` を `value` にして前の値を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC なら属性を `value` にして前の値 (最後のエラーは変えない)。DC でなければ `error` で 0xFFFFFFFF @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, Kept, u32, WinError) -> Result<Reply, End>)]
fn keep(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, which: Kept, value: u32, error: WinError) -> Result<Reply, End> {
    let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) else {
        return ctx.fail(error, INVALID);
    };
    Ok(Reply::Return(current.attributes.keep(which, value)))
}

/// 属性 `which` の値を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC なら属性の値 (最後のエラーは変えない)。DC でなければ ERROR_INVALID_PARAMETER で 0xFFFFFFFF @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, Kept) -> Result<Reply, End>)]
fn kept(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, which: Kept) -> Result<Reply, End> {
    let Some(attributes) = ctx.dll().dc_ref(Hgdi(dc)).map(|dc| dc.attributes) else {
        return ctx.fail(WinError::INVALID_PARAMETER, INVALID);
    };
    Ok(Reply::Return(attributes.kept(which)))
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC のブラシの色を (確かめずに) 替えて前の色。DC でなければ ERROR_INVALID_PARAMETER で CLR_INVALID @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `keep` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Color)) -> Result<Reply, End>)]
fn set_dc_brush_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc, color): (Hdc, Color)) -> Result<Reply, End> {
    keep(ctx, dc.0, Kept::Brush, color.0, WinError::INVALID_PARAMETER)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC のブラシの色。DC でなければ ERROR_INVALID_PARAMETER で CLR_INVALID @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `kept` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn get_dc_brush_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    kept(ctx, dc.0, Kept::Brush)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC のペンの色を (確かめずに) 替えて前の色。DC でなければ ERROR_INVALID_PARAMETER で CLR_INVALID @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `keep` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Color)) -> Result<Reply, End>)]
fn set_dc_pen_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc, color): (Hdc, Color)) -> Result<Reply, End> {
    keep(ctx, dc.0, Kept::Pen, color.0, WinError::INVALID_PARAMETER)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC のペンの色。DC でなければ ERROR_INVALID_PARAMETER で CLR_INVALID @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `kept` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn get_dc_pen_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    kept(ctx, dc.0, Kept::Pen)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC の向きを (確かめずに) 替えて前の向き。NULL は ERROR_INVALID_HANDLE、他の DC でないハンドルは ERROR_INVALID_PARAMETER で GDI_ERROR。右から左などの向きで描く関数は [`undrawable`] が止める @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `keep` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number)) -> Result<Reply, End>)]
fn set_layout(ctx: &mut Ctx<'_, '_, Gdi>, (dc, layout): (Hdc, Number)) -> Result<Reply, End> {
    let error = if dc.0 == 0 { WinError::INVALID_HANDLE } else { WinError::INVALID_PARAMETER };
    keep(ctx, dc.0, Kept::Layout, layout.0, error)
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: DC の向き。DC でなければ ERROR_INVALID_PARAMETER で GDI_ERROR @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `kept` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn get_layout(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    kept(ctx, dc.0, Kept::Layout)
}

/// SetICMMode(ICM_ON) の前の DC。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Managed {
    /// DIB セクションを選んでいる DC (色の管理は働かない)。
    Section,
    /// 一度 ON にできた DC。
    Before,
    /// 初めて ON にする DC の、選んでいる色空間の変換の作り方。
    First(Transform),
}

/// 最後のエラーの変わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IcmError {
    /// 変えない。
    Keep,
    /// 値を書く。
    Set(WinError),
    /// sRGB のプロファイルの名前を求める ([`super::colorspace::name_profile`])。
    Name,
}

/// SetICMMode の答え: 次の状態、返す値、最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IcmStep {
    /// 次の状態。
    pub next: u32,
    /// 返す値。
    pub answer: u32,
    /// 最後のエラー。
    pub error: IcmError,
}

/// 状態 `current` の DC への SetICMMode(`mode`)。`managed` は ON にするときの DC の様子。
///
/// # 契約
/// - 拒む: ON にする DC の色空間の変換が `Unmeasured` なら `None`
/// - 後: ICM_QUERY は状態を返して変えない。OFF と DONE_OUTSIDEDC はその状態にして TRUE。ON は、既に ON なら何も変えずに TRUE。ON でなければ、一度 ON にできた DC ならエラーを変えずに TRUE、初めてなら色空間の変換の作り方どおりの最後のエラーで TRUE (作れなければ OFF にして 0)、DIB セクションの DC なら OFF にして 0。他の値は変えずに ERROR_INVALID_PARAMETER で 0 @kani(gdi_icm_step) @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests colorspw::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 値はどれでも (証明 gdi_icm_step が全ての値を確かめる)
pub(super) const fn icm_step(current: u32, managed: Managed, mode: u32) -> Option<IcmStep> {
    Some(match mode {
        ICM_QUERY => IcmStep { next: current, answer: current, error: IcmError::Keep },
        ICM_OFF | ICM_OUTSIDE => IcmStep { next: mode, answer: TRUE, error: IcmError::Keep },
        ICM_ON if current == ICM_ON => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Keep },
        ICM_ON => match managed {
            Managed::Section => IcmStep { next: ICM_OFF, answer: 0, error: IcmError::Name },
            Managed::First(Transform::Invalid) => IcmStep { next: ICM_OFF, answer: 0, error: IcmError::Set(WinError::INVALID_PARAMETER) },
            Managed::Before => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Keep },
            Managed::First(Transform::Ready) => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Set(WinError::SUCCESS) },
            Managed::First(Transform::Named) => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Name },
            Managed::First(Transform::Denied) => IcmStep { next: ICM_ON, answer: TRUE, error: IcmError::Set(WinError::ACCESS_DENIED) },
            Managed::First(Transform::Unmeasured) => return None,
        },
        _ => IcmStep { next: current, answer: 0, error: IcmError::Set(WinError::INVALID_PARAMETER) },
    })
}

/// # 契約
/// - 拒む: 初めて ON にする DC の、端点とガンマの一部だけが 0 の色空間 (Windows で測っていない) なら `End`
/// - 後: DC の色の管理の状態を [`icm_step`] のとおりにして返す。NULL は ERROR_INVALID_HANDLE、他の DC でないハンドルは ERROR_INVALID_PARAMETER で 0 @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number)) -> Result<Reply, End>)]
fn set_icm_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (Hdc, Number)) -> Result<Reply, End> {
    let Some(attributes) = ctx.dll().dc_ref(Hgdi(dc.0)).map(|dc| dc.attributes) else {
        return ctx.fail(if dc.0 == 0 { WinError::INVALID_HANDLE } else { WinError::INVALID_PARAMETER }, 0);
    };
    let managed = ctx.dll().managed_on(Hgdi(dc.0), attributes.color_space);
    let step = icm_step(attributes.icm, managed, mode.0).ok_or(unsupported("SetICMMode", Gdi32Case::PartlyCalibrated))?;
    let gdi = ctx.dll_mut();
    if let Some(current) = gdi.dc_state_mut(Hgdi(dc.0)) {
        current.attributes.icm = step.next;
    }
    if mode.0 == ICM_ON {
        // ON にできなかった DC は変換を失い、次に ON にするとき作り直す (guest/dcattr.golden の managed.device)。
        if step.next == ICM_ON {
            gdi.managed.insert(Hgdi(dc.0));
        } else {
            gdi.managed.remove(&Hgdi(dc.0));
        }
    }
    match step.error {
        IcmError::Keep => {}
        IcmError::Set(error) => {
            // 標準の色空間の変換も sRGB のプロファイルの名前を求める (guest/gdifault.golden の icm.section)。
            ctx.dll_mut().profile_named |= error == WinError::SUCCESS;
            ctx.set_last_error(error)?;
        }
        IcmError::Name => super::colorspace::name_profile(ctx)?,
    }
    Ok(Reply::Return(step.answer))
}

/// 描く先 `surface` の原点を聞くウィンドウ。
///
/// # 契約
/// - 拒む: 画面とビットマップなら `None`
/// - 後: ウィンドウの DC ならそのウィンドウの部分 (画面とビットマップの原点は (0, 0) で、聞くウィンドウは無い) @kani(gdi_surface_origin) @test(sake::guests dcattr::the_default_host_matches_windows)
const fn asked_window(surface: Surface) -> Option<Pane> {
    match surface {
        Surface::Bitmap(_) | Surface::Screen => None,
        Surface::Window(hwnd) => Some(Pane::Client(hwnd)),
        Surface::Frame(hwnd) => Some(Pane::Whole(hwnd)),
    }
}

/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 面の左上の画面の座標 (メモリ DC と画面は (0, 0)、ウィンドウはクライアントの左上) を書いて TRUE。DC でないハンドルか NULL の出力先は何も書かずに FALSE。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
fn get_dc_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "GetDCOrgEx";
    let Some(surface) = ctx.dll().dc_ref(Hgdi(dc.0)).map(|dc| dc.surface) else {
        return Ok(Reply::Return(FALSE));
    };
    if out.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let origin = match asked_window(surface) {
        None => (0, 0),
        Some(pane) => ctx.dll().windows.origin(pane).ok_or(state("DC のウィンドウが無い"))?,
    };
    write_pair(ctx, API, out.get(), [origin.0, origin.1])?;
    Ok(Reply::Return(TRUE))
}

/// 二つの符号つきの語を書く。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, [i32; 2]) -> Result<(), End>)]
fn write_pair(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, out: u32, pair: [i32; 2]) -> Result<(), End> {
    let bytes = super::attrs::point_bytes(pair);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(api, Gdi32Case::UnwritableOut)
}

/// 束ねる数 `current` のスレッドへの GdiSetBatchLimit(`limit`): 次の数と返す値。
///
/// # 契約
/// - 後: 0 は 20 に、1 から 20 はその数にして前の数を返す。20 より大きければ変えずに 0。次の数は必ず 1 から 20 @kani(gdi_batch_step) @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 値はどれでも (証明 gdi_batch_step が全ての値を確かめる)
pub(super) const fn batch_step(current: u32, limit: u32) -> (u32, u32) {
    match limit {
        0 => (BATCH, current),
        1..=BATCH => (limit, current),
        _ => (current, 0),
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: 呼び出し元のスレッドの束ねる数を [`batch_step`] のとおりにして返す。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Number,)) -> Result<Reply, End>)]
fn gdi_set_batch_limit(ctx: &mut Ctx<'_, '_, Gdi>, (limit,): (Number,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let slot = ctx.dll_mut().batches.entry(thread).or_insert(BATCH);
    let (next, answer) = batch_step(*slot, limit.0);
    *slot = next;
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: なし
/// - 後: 呼び出し元のスレッドの束ねる数。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, ()) -> Result<Reply, End>)]
fn gdi_get_batch_limit(ctx: &mut Ctx<'_, '_, Gdi>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    Ok(Reply::Return(ctx.dll().batches.get(&thread).copied().absent(Absent::Unset, BATCH)))
}

/// 覚えた大きさ `kept` の答え。
///
/// # 契約
/// - 後: 覚えた大きさ。覚えていなければ (0, 0) @kani(gdi_bitmap_dimension) @test(sake::guests dcattr::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (写すだけ)
fn told_dimension(kept: Option<&[i32; 2]>) -> [i32; 2] {
    kept.copied().absent(Absent::Unset, [0, 0])
}

/// ビットマップの覚え書きの大きさ (覚えていなければ (0, 0))。
fn dimension(gdi: &Gdi, bitmap: u32) -> Option<[i32; 2]> {
    match gdi.get(Hgdi(bitmap)) {
        Some(Object::Bitmap(..)) => Some(told_dimension(gdi.dimensions.get(&Hgdi(bitmap)))),
        _ => None,
    }
}

/// # 契約
/// - 拒む: 読めるが書けないなど、測っていない失敗の出力先なら `End`
/// - 後: ビットマップ (標準のものも) なら大きさを覚え、`old` が NULL でなければ前の大きさを書いて TRUE。`old` へ書けなければ、大きさは覚えて FALSE。ビットマップでなければ何も書かずに FALSE。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
/// - 順序: 大きさを覚えてから前の大きさを書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hbitmap, Extent, Extent, Va)) -> Result<Reply, End>)]
fn set_bitmap_dimension_ex(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap, width, height, old): (Hbitmap, Extent, Extent, Va)) -> Result<Reply, End> {
    let Some(previous) = dimension(ctx.dll(), bitmap.0) else {
        return Ok(Reply::Return(FALSE));
    };
    ctx.dll_mut().dimensions.insert(Hgdi(bitmap.0), [width.0, height.0]);
    if old.get() == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let bytes = super::attrs::point_bytes(previous);
    let written = abi::write_bytes(ctx.core().process, ctx.env(), old, &bytes).or_none()?;
    Ok(Reply::Return(if written.is_some() { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: NULL でない書けない出力先 (Windows で測っていない) なら `End`
/// - 後: ビットマップ (標準のものも) なら覚えた大きさを書いて TRUE。ビットマップでないか出力先が NULL なら何も書かずに FALSE。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hbitmap, Va)) -> Result<Reply, End>)]
fn get_bitmap_dimension_ex(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap, out): (Hbitmap, Va)) -> Result<Reply, End> {
    match dimension(ctx.dll(), bitmap.0) {
        Some(size) if out.get() != 0 => {
            write_pair(ctx, "GetBitmapDimensionEx", out.get(), size)?;
            Ok(Reply::Return(TRUE))
        }
        _ => Ok(Reply::Return(FALSE)),
    }
}
