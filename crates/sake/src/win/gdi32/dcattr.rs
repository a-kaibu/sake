//! DC の残りの属性 (gdi32 の `SetDCBrushColor`・`GetDCBrushColor`・`SetDCPenColor`・`GetDCPenColor`・`SetLayout`・`GetLayout`・
//! `SetICMMode`・`GetDCOrgEx`)、スレッドの束ねる数 (`GdiSetBatchLimit`・`GdiGetBatchLimit`)、ビットマップの覚え書きの大きさ
//! (`SetBitmapDimensionEx`・`GetBitmapDimensionEx`)。
//!
//! 全て Windows 実機 (guest/dcattr.golden と guest/gdifault.golden) で測った。
//! - 色と向き: 値を確かめずに覚えて前の値を返す。SaveDC で一緒に積む。NULL・消した DC・DC でないハンドルは
//!   ERROR_INVALID_PARAMETER で 0xFFFFFFFF (SetLayout の NULL だけは ERROR_INVALID_HANDLE)。
//! - DC_BRUSH と DC_PEN は、選んだときでなく描くときの DC の色で描く。色の読み方は [`super::colorref::drawn`]。
//! - 束ねる数: 初めは 20。1 から 20 はその数、0 は 20 にして前の数を返す。20 より大きければ変えずに 0。

#[cfg(kani)]
mod proofs;

use super::colorref::drawn;
use super::pen::Pen;
use super::{Brush, DcState, Gdi, Hgdi, Object, Surface, stock};
use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::Reply;

/// DC の残りの属性の関数。
pub static APIS: [Api; 12] = [
    api!(Gdi32, "SetDCBrushColor", set_dc_brush_color),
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
///
/// # 契約
/// - 後: 標準のオブジェクトの番号 20 のハンドル
pub(super) const fn default_color_space() -> Hgdi {
    stock(COLOR_SPACE)
}

/// DC の状態が、画素への効き目を測っていない描画の設定か。
///
/// # 契約
/// - 後: LAYOUT_BITMAPORIENTATIONPRESERVED 以外の向きのビットがあれば `MirroredLayout`、色の管理が ON で標準でない色空間なら `ManagedColors`、他は `None` @kani(gdi_undrawable)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&DcState) -> Option<Gdi32Case>)]
pub(super) fn undrawable(dc: &DcState) -> Option<Gdi32Case> {
    let attributes = &dc.attributes;
    if attributes.layout & !KEEP_BITMAPS != 0 {
        return Some(Gdi32Case::MirroredLayout);
    }
    (attributes.icm == ICM_ON && attributes.color_space.0 != default_color_space().0).then_some(Gdi32Case::ManagedColors)
}

impl Gdi {
    /// DC の状態 `dc` で描くときのブラシ `handle`。DC_BRUSH は DC のブラシの色の単色。
    ///
    /// # 契約
    /// - 拒む: ブラシでなければ `None`
    /// - 後: DC_BRUSH なら `dc` のブラシの色を [`drawn`] で読んだ単色、他のブラシはそのまま @test(sake::guests dcattr::the_default_host_matches_windows)
    pub(super) fn brush_on(&self, dc: &DcState, handle: Hgdi) -> Option<Brush> {
        if handle == stock(DC_BRUSH) {
            return Some(Brush::Solid(drawn(dc.attributes.brush_color, self.palette(dc.palette).unwrap_or(&[]))));
        }
        self.brush(handle)
    }

    /// DC の状態 `dc` で描くときの、選んでいるペン。DC_PEN は DC のペンの色。
    ///
    /// # 契約
    /// - 拒む: ペンが無ければ `None`
    /// - 後: DC_PEN なら `dc` のペンの色を [`drawn`] で読んだ色のペン、他のペンはそのまま @test(sake::guests dcattr::the_default_host_matches_windows)
    pub(super) fn pen_on(&self, dc: &DcState) -> Option<Pen> {
        let mut pen = self.pen(dc.pen)?;
        if dc.pen == stock(DC_PEN) {
            pen.color = drawn(dc.attributes.pen_color, self.palette(dc.palette).unwrap_or(&[])).colorref();
        }
        Some(pen)
    }
}

/// 覚えるだけの属性。
#[derive(Clone, Copy, Debug)]
enum Kept {
    Brush,
    Pen,
    Layout,
}

/// 属性 `which` を `value` にして前の値を返す。
///
/// # 契約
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
    let slot = match which {
        Kept::Brush => &mut current.attributes.brush_color,
        Kept::Pen => &mut current.attributes.pen_color,
        Kept::Layout => &mut current.attributes.layout,
    };
    Ok(Reply::Return(std::mem::replace(slot, value)))
}

/// 属性 `which` の値を返す。
///
/// # 契約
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
    Ok(Reply::Return(match which {
        Kept::Brush => attributes.brush_color,
        Kept::Pen => attributes.pen_color,
        Kept::Layout => attributes.layout,
    }))
}

/// # 契約
/// - 後: DC のブラシの色を (確かめずに) 替えて前の色。DC でなければ ERROR_INVALID_PARAMETER で CLR_INVALID @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `keep` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_dc_brush_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc, color): (u32, u32)) -> Result<Reply, End> {
    keep(ctx, dc, Kept::Brush, color, WinError::INVALID_PARAMETER)
}

/// # 契約
/// - 後: DC のブラシの色。DC でなければ ERROR_INVALID_PARAMETER で CLR_INVALID @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `kept` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_dc_brush_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    kept(ctx, dc, Kept::Brush)
}

/// # 契約
/// - 後: DC のペンの色を (確かめずに) 替えて前の色。DC でなければ ERROR_INVALID_PARAMETER で CLR_INVALID @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `keep` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_dc_pen_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc, color): (u32, u32)) -> Result<Reply, End> {
    keep(ctx, dc, Kept::Pen, color, WinError::INVALID_PARAMETER)
}

/// # 契約
/// - 後: DC のペンの色。DC でなければ ERROR_INVALID_PARAMETER で CLR_INVALID @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `kept` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_dc_pen_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    kept(ctx, dc, Kept::Pen)
}

/// # 契約
/// - 後: DC の向きを (確かめずに) 替えて前の向き。NULL は ERROR_INVALID_HANDLE、他の DC でないハンドルは ERROR_INVALID_PARAMETER で GDI_ERROR。右から左などの向きで描く関数は [`undrawable`] が止める @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `keep` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_layout(ctx: &mut Ctx<'_, '_, Gdi>, (dc, layout): (u32, u32)) -> Result<Reply, End> {
    let error = if dc == 0 { WinError::INVALID_HANDLE } else { WinError::INVALID_PARAMETER };
    keep(ctx, dc, Kept::Layout, layout, error)
}

/// # 契約
/// - 後: DC の向き。DC でなければ ERROR_INVALID_PARAMETER で GDI_ERROR @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `kept` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn get_layout(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    kept(ctx, dc, Kept::Layout)
}

/// SetICMMode の答え: 次の状態、返す値、最後のエラー (`None` は変えない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct IcmStep {
    /// 次の状態。
    pub next: u32,
    /// 返す値。
    pub answer: u32,
    /// 最後のエラー。
    pub error: Option<WinError>,
}

/// 状態 `current` の DC (標準の色空間を選んでいれば `standard`) への SetICMMode(`mode`)。
///
/// # 契約
/// - 後: ICM_QUERY は状態を返して変えない。OFF・ON・DONE_OUTSIDEDC はその状態にして TRUE で、ON でなかった DC を ON にするときだけ最後のエラーを書く (標準の色空間なら 0、他は ERROR_ACCESS_DENIED)。他の値は変えずに ERROR_INVALID_PARAMETER で 0 @kani(gdi_icm_step) @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests colorsp::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 値はどれでも (証明 gdi_icm_step が全ての値を確かめる)
#[flux_rs::spec(fn(u32, bool, u32) -> IcmStep)]
pub(super) const fn icm_step(current: u32, standard: bool, mode: u32) -> IcmStep {
    match mode {
        ICM_QUERY => IcmStep { next: current, answer: current, error: None },
        ICM_ON if current != ICM_ON => IcmStep { next: ICM_ON, answer: TRUE, error: Some(if standard { WinError::SUCCESS } else { WinError::ACCESS_DENIED }) },
        ICM_OFF | ICM_ON | ICM_OUTSIDE => IcmStep { next: mode, answer: TRUE, error: None },
        _ => IcmStep { next: current, answer: 0, error: Some(WinError::INVALID_PARAMETER) },
    }
}

/// # 契約
/// - 後: DC の色の管理の状態を [`icm_step`] のとおりにして返す。NULL は ERROR_INVALID_HANDLE、他の DC でないハンドルは ERROR_INVALID_PARAMETER で 0 @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn set_icm_mode(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (u32, u32)) -> Result<Reply, End> {
    let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) else {
        return ctx.fail(if dc == 0 { WinError::INVALID_HANDLE } else { WinError::INVALID_PARAMETER }, 0);
    };
    let step = icm_step(current.attributes.icm, current.attributes.color_space == default_color_space(), mode);
    current.attributes.icm = step.next;
    match step.error {
        Some(error) => ctx.fail(error, step.answer),
        None => Ok(Reply::Return(step.answer)),
    }
}

/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 面の左上の画面の座標 (メモリ DC と画面は (0, 0)、ウィンドウはクライアントの左上) を書いて TRUE。DC でないハンドルか NULL の出力先は何も書かずに FALSE。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_dc_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetDCOrgEx";
    let Some(surface) = ctx.dll().dc_ref(Hgdi(dc)).map(|dc| dc.surface) else {
        return Ok(Reply::Return(FALSE));
    };
    if out == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let origin = match surface {
        Surface::Bitmap(_) | Surface::Screen => (0, 0),
        Surface::Window(hwnd) => super::needs::client_origin(ctx, hwnd)?,
    };
    write_pair(ctx, API, out, [origin.0, origin.1])?;
    Ok(Reply::Return(TRUE))
}

/// 二つの符号つきの語を書く。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: `out` から二つの語
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリに書くだけ)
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
#[flux_rs::spec(fn(u32, u32) -> (u32, u32))]
pub(super) const fn batch_step(current: u32, limit: u32) -> (u32, u32) {
    match limit {
        0 => (BATCH, current),
        1..=BATCH => (limit, current),
        _ => (current, 0),
    }
}

/// # 契約
/// - 後: 呼び出し元のスレッドの束ねる数を [`batch_step`] のとおりにして返す。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn gdi_set_batch_limit(ctx: &mut Ctx<'_, '_, Gdi>, (limit,): (u32,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let slot = ctx.dll_mut().batches.entry(thread).or_insert(BATCH);
    let (next, answer) = batch_step(*slot, limit);
    *slot = next;
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 後: 呼び出し元のスレッドの束ねる数。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, ()) -> Result<Reply, End>)]
fn gdi_get_batch_limit(ctx: &mut Ctx<'_, '_, Gdi>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    Ok(Reply::Return(ctx.dll().batches.get(&thread).copied().unwrap_or(BATCH)))
}

/// ビットマップの覚え書きの大きさ (覚えていなければ (0, 0))。
///
/// # 契約
/// - 拒む: ビットマップでなければ `None`
/// - 後: SetBitmapDimensionEx が最後に覚えた大きさ
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, u32) -> Option<[i32; 2]>)]
fn dimension(gdi: &Gdi, bitmap: u32) -> Option<[i32; 2]> {
    match gdi.get(Hgdi(bitmap)) {
        Some(Object::Bitmap(..)) => Some(gdi.dimensions.get(&Hgdi(bitmap)).copied().unwrap_or([0, 0])),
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
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_bitmap_dimension_ex(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap, width, height, old): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let Some(previous) = dimension(ctx.dll(), bitmap) else {
        return Ok(Reply::Return(FALSE));
    };
    ctx.dll_mut().dimensions.insert(Hgdi(bitmap), [width.cast_signed(), height.cast_signed()]);
    if old == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let bytes = super::attrs::point_bytes(previous);
    let written = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(old), &bytes).or_none()?;
    Ok(Reply::Return(if written.is_some() { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: NULL でない書けない出力先 (Windows で測っていない) なら `End`
/// - 後: ビットマップ (標準のものも) なら覚えた大きさを書いて TRUE。ビットマップでないか出力先が NULL なら何も書かずに FALSE。最後のエラーは変えない @test(sake::guests dcattr::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_bitmap_dimension_ex(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap, out): (u32, u32)) -> Result<Reply, End> {
    match dimension(ctx.dll(), bitmap) {
        Some(size) if out != 0 => {
            write_pair(ctx, "GetBitmapDimensionEx", out, size)?;
            Ok(Reply::Return(TRUE))
        }
        _ => Ok(Reply::Return(FALSE)),
    }
}
