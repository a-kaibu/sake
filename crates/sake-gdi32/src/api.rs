//! gdi32 の関数の表と、オブジェクトの関数 (DC、DIB セクション、ブラシ、選択、削除、色表)。
//! 描画の関数は [`super::draw`]。

use sake::win::args::RecordableDc;
use crate::cases::Gdi32Case;
use kome::Resource;

use super::draw::{gdi_alpha_blend, gdi_transparent_blt, bit_blt, mask_blt, plg_blt, gradient_fill, stretch_blt, stretch_di_bits, set_di_bits_to_device, line_to, rectangle, ellipse, round_rect, angle_arc, arc, arc_to, chord, pie, polygon, polyline, poly_bezier, poly_bezier_to, poly_polygon, polyline_to, gdi_flush, poly_polyline, pat_blt, pixelwise, clipping};
use sake_gdi32_core::clipping;
use sake_gdi32_core::dibsection::calls::{CreateDibSection, Sections};
use super::deletion::freeing;
use super::making::selection;
use sake_gdi32_core::selecting::calls as calls_select;
use sake_gdi32_core::{colortable, freeing as freed, pixels};
use self::colors::color_tables;

mod colors;
use super::pen;
use sake_gdi32_core::tools::calls;
use sake_geom::Size;
use super::surface::{Depth, Layout};
use super::{Bitmap, DcState, Dib, Hgdi, Object};
use sake::end::End;
use sake::win::error::WinError;
use sake::guest::{PageLen, Va, host_len};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::abi::{self, Guest};
use sake::win::{Reply, state};
use sake::win::ctx::Ctx;
use crate::Gdi;

/// 実装している gdi32 の関数。
pub static APIS: [Api; 52] = [
    api!(Gdi32, "CreateCompatibleDC", pure(selection) calls_select::create_compatible_dc),
    api!(Gdi32, "DeleteDC", portable delete_dc),
    api!(Gdi32, "CreateDIBSection", step(sections) CreateDibSection),
    api!(Gdi32, "SelectObject", step(selection) freed::Freeing<calls_select::SelectObject>),
    api!(Gdi32, "DeleteObject", step(freeing) freed::Freeing<freed::DeleteObject>),
    api!(Gdi32, "CreateSolidBrush", pure(pen::tools) calls::create_solid_brush),
    api!(Gdi32, "CreateHatchBrush", pure(pen::tools) calls::create_hatch_brush),
    api!(Gdi32, "PatBlt", portable pat_blt),
    api!(Gdi32, "PolyPolyline", poly_polyline),
    api!(Gdi32, "SetPixelV", narrow pure(pixelwise) pixels::set_pixel_v),
    api!(Gdi32, "BitBlt", portable bit_blt),
    api!(Gdi32, "MaskBlt", mask_blt),
    api!(Gdi32, "PlgBlt", plg_blt),
    api!(Gdi32, "GdiGradientFill", portable gradient_fill),
    api!(Gdi32, "StretchBlt", portable stretch_blt),
    api!(Gdi32, "StretchDIBits", stretch_di_bits),
    api!(Gdi32, "SetDIBitsToDevice", set_di_bits_to_device),
    api!(Gdi32, "LineTo", portable line_to),
    api!(Gdi32, "Rectangle", portable rectangle),
    api!(Gdi32, "Ellipse", portable ellipse),
    api!(Gdi32, "Arc", arc),
    api!(Gdi32, "ArcTo", arc_to),
    api!(Gdi32, "AngleArc", angle_arc),
    api!(Gdi32, "Chord", chord),
    api!(Gdi32, "Pie", pie),
    api!(Gdi32, "RoundRect", portable round_rect),
    api!(Gdi32, "Polygon", portable polygon),
    api!(Gdi32, "Polyline", portable polyline),
    api!(Gdi32, "PolyBezier", poly_bezier),
    api!(Gdi32, "PolyBezierTo", poly_bezier_to),
    api!(Gdi32, "PolyPolygon", poly_polygon),
    api!(Gdi32, "PolylineTo", polyline_to),
    api!(Gdi32, "GdiAlphaBlend", portable gdi_alpha_blend),
    api!(Gdi32, "GdiTransparentBlt", portable gdi_transparent_blt),
    api!(Gdi32, "SetPixel", narrow pure(pixelwise) pixels::set_pixel),
    api!(Gdi32, "GetPixel", pure(pixelwise) pixels::get_pixel),
    api!(Gdi32, "GetClipBox", narrow pure(clipping) clipping::get_clip_box),
    api!(Gdi32, "IntersectClipRect", pure(clipping) clipping::intersect_clip_rect),
    api!(Gdi32, "PtVisible", narrow pure(clipping) clipping::pt_visible),
    api!(Gdi32, "RectVisible", pure(clipping) clipping::rect_visible),
    api!(Gdi32, "OffsetClipRgn", narrow pure(clipping) clipping::offset_clip_rgn),
    api!(Gdi32, "ExcludeClipRect", pure(clipping) clipping::exclude_clip_rect),
    api!(Gdi32, "SelectClipRgn", pure(clipping) clipping::select_clip_rgn),
    api!(Gdi32, "ExtSelectClipRgn", narrow pure(clipping) clipping::ext_select_clip_rgn),
    api!(Gdi32, "GetClipRgn", pure(clipping) clipping::get_clip_rgn),
    api!(Gdi32, "FillRgn", narrow pure(clipping) clipping::fill_rgn),
    api!(Gdi32, "PaintRgn", narrow pure(clipping) clipping::paint_rgn),
    api!(Gdi32, "InvertRgn", narrow pure(clipping) clipping::invert_rgn),
    api!(Gdi32, "FrameRgn", narrow pure(clipping) clipping::frame_rgn),
    api!(Gdi32, "GdiFlush", portable gdi_flush),
    api!(Gdi32, "SetDIBColorTable", narrow pure(color_tables) colortable::set_dib_color_table),
    api!(Gdi32, "GetDIBColorTable", narrow pure(color_tables) colortable::get_dib_color_table),
];

/// そのハンドルの DC の現在の状態。
pub(super) fn dc_ref_of<'a>(gdi: &'a Gdi, api: &'static str, handle: u32) -> Result<&'a DcState, End> {
    gdi.dc_ref(Hgdi(handle)).ok_or(unsupported(api, Gdi32Case::NotDc))
}

/// # 契約
/// - 拒む: DC でないか、ウィンドウの DC (ReleaseDC・EndPaint で返す)なら `End`
/// - 後: CreateDCA の表示の装置の DC は、作ったままなら消して TRUE、ReleaseDC の後なら残して FALSE (最後のエラーは変えない) @test(sake::guests createdc::the_default_host_matches_windows)。もう消した DC は最後のエラーを変えずに FALSE @test(sake::guests gdirandom::the_default_host_matches_windows)。他は選んでいたビットマップを放し、DC を消して TRUE。WMF の DC は ERROR_INVALID_HANDLE で FALSE、EMF の DC は消して TRUE @test(sake::guests gdimetafile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (RecordableDc,)) -> Result<Reply, End>)]
fn delete_dc(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (RecordableDc,)) -> Result<Reply, End> {
    match super::metafile::recording_format(ctx.dll(), dc.0) {
        // WMF の DC は消せない (guest/gdimeta.golden の deletedc)。
        Some(super::metafile::Format::Windows) => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
        // EMF の DC は消せる (guest/gdimetafile.golden の memory.deletedc)。
        Some(super::metafile::Format::Enhanced) => {
            super::metafile::abandon(ctx, dc.0);
            release_orphans(ctx)?;
            return Ok(Reply::Return(TRUE));
        }
        None => {}
    }
    match ctx.dll().display(Hgdi(dc.0)).map(super::display::delete_answer) {
        Some(super::display::Delete::Refuse) => return Ok(Reply::Return(0)),
        Some(super::display::Delete::Remove) => {
            ctx.dll_mut().delete_display(Hgdi(dc.0));
            return Ok(Reply::Return(TRUE));
        }
        None => {}
    }
    if ctx.dll().is_dead_dc(Hgdi(dc.0)) {
        return Ok(Reply::Return(FALSE));
    }
    dc_ref_of(ctx.dll(), "DeleteDC", dc.0)?.bitmap().ok_or(unsupported("DeleteDC", Gdi32Case::WindowDcReleasable))?;
    ctx.dll_mut().retire_dc(Hgdi(dc.0));
    release_orphans(ctx)?;
    Ok(Reply::Return(TRUE))
}

/// DIB の画素のメモリの長さ (ページの倍数)。
pub(super) fn dib_mapped(layout: Layout) -> Result<PageLen, End> {
    PageLen::covering(layout.bytes()).ok_or(End::Limit(Resource::BackingBytes))
}

/// DIB の画素のメモリを確保する (中身は 0)。
pub(super) fn dib_bits(ctx: &mut Ctx<'_, '_, Gdi>, layout: Layout) -> Result<Va, End> {
    super::needs::allocate_dib_bits(ctx, dib_mapped(layout)?)
}

/// DIB のビットマップを覚えてハンドルを返す。
fn insert_dib(ctx: &mut Ctx<'_, '_, Gdi>, dib: Dib) -> Result<Hgdi, End> {
    ctx.dll_mut().insert(Object::Bitmap(Bitmap::Dib(dib), None)).ok_or(End::Limit(Resource::Objects))
}

/// 下から上の 32 ビットの画素 0 の DIB のビットマップを作る (ImageList_Read の ILC_COLOR32 の絵)。
///
/// # 契約
/// - 拒む: 並びを作れない大きさなら `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: ビットマップのハンドルと、画素のメモリの先頭 @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 確保した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Size<u32>) -> Result<(Hgdi, Va), End>)]
pub fn strip_dib(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, Size { width, height }: Size<u32>) -> Result<(Hgdi, Va), End> {
    let layout = Layout::new(Size { width: width.cast_signed(), height: height.cast_signed() }, Depth::Rgb32).ok_or(unsupported(api, Gdi32Case::DibBadSize))?;
    let bits = dib_bits(ctx, layout)?;
    Ok((insert_dib(ctx, Dib { bits, mapped: dib_mapped(layout)?.get(), layout, palette: Vec::new() })?, bits))
}

/// 並び `layout` の DIB のビットマップを作り、その並びの画素 `bits` を書く (OleLoadPicture の絵。CreateDIBSection と同じ DIB)。
///
/// # 契約
/// - 前: `bits` は `layout` の全体のバイト数 @caller
/// - 拒む: 画素の数が合わない、書けなければ `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 画素を書いた DIB のビットマップのハンドル @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests olebmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 確保した後で書けなければ確保を戻してから止まる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Layout, &[u8]) -> Result<Hgdi, End>)]
pub fn picture_dib(ctx: &mut Ctx<'_, '_, Gdi>, layout: Layout, pixels: &[u8]) -> Result<Hgdi, End> {
    if pixels.len() != host_len(layout.bytes()) {
        return Err(state("絵の画素の数"));
    }
    let bits = dib_bits(ctx, layout)?;
    if abi::write_bytes(ctx.core().process, ctx.env(), bits, pixels).or_none()?.is_none() {
        ctx.free_pages(bits)?;
        return Err(state("DIB の画素を書けない"));
    }
    insert_dib(ctx, Dib { bits, mapped: dib_mapped(layout)?.get(), layout, palette: Vec::new() })
}

/// DC に選んでいない DIB のビットマップを消し、画素のメモリを解放する (IPicture の Release)。
///
/// # 契約
/// - 拒む: DC に選んであれば `End`
/// - 後: ビットマップを外し、画素のメモリを解放する。ゲストが先に DeleteObject で消していれば何もしない @test(sake::guests olepicture::the_default_host_matches_windows) @test(sake::guests olebmp::the_default_host_matches_windows)
pub fn delete_dib(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi) -> Result<(), End> {
    let Some(object) = ctx.dll().get(bitmap) else {
        return Ok(());
    };
    let Object::Bitmap(Bitmap::Dib(_), owner) = object else {
        return Err(state("絵のビットマップの番号が DIB でない"));
    };
    if owner.is_some() {
        return Err(unsupported(api, Gdi32Case::PictureBitmapSelectedInDc));
    }
    if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = ctx.dll_mut().remove(bitmap) {
        ctx.free_pages(dib.bits)?;
    }
    Ok(())
}

/// 選んだまま消したもののうち、選んでいる DC が無くなったものを消し、DIB の画素のメモリを返す。
///
/// # 契約
/// - 後: [`Gdi::orphans`] で消し、そのメモリを解放する @test(sake::guests gdirandom::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — オブジェクトを消した後でメモリの解放が止まる
/// - 順序: オブジェクトを消してからメモリを解放する
#[flux_rs::spec(fn(&mut Ctx<Gdi>) -> Result<(), End>)]
pub(super) fn release_orphans(ctx: &mut Ctx<'_, '_, Gdi>) -> Result<(), End> {
    for bits in ctx.dll_mut().orphans() {
        ctx.free_pages(bits)?;
    }
    Ok(())
}

/// ほかの DLL と gdi32 の内の描画が、作ったオブジェクトを `DeleteObject` の規則で消す。
///
/// # 契約
/// - 拒む: [`freed::delete`] の拒むもの (DC に選んであるパレットなど)
/// - 後: 消して、DIB なら画素のメモリを返す @test(sake::guests imagelist::the_default_host_matches_windows)
pub fn delete_object(ctx: &mut Ctx<'_, '_, Gdi>, object: Hgdi) -> Result<(), End> {
    let deleted = freed::delete(freeing(ctx), object).map_err(|halt| sake::win::step::ended("DeleteObject", halt))?;
    for base in deleted.bases {
        ctx.free_pages(base)?;
    }
    Ok(())
}

/// CreateDIBSection の借りる状態。
fn sections<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Sections<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Sections { table: gdi, guest: sake::win::step::Guest::new(env, process) }
}

impl sake_gdi32_core::dibsection::calls::Table for Gdi {
    fn insert_dib(&mut self, dib: Dib) -> Option<Hgdi> {
        self.insert(Object::Bitmap(Bitmap::Dib(dib), None))
    }
}
