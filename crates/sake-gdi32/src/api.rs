//! gdi32 の関数の表と、オブジェクトの関数 (DC、DIB セクション、ブラシ、選択、削除、色表)。
//! 描画の関数は [`super::draw`]。

use crate::cases::Gdi32Case;
use kome::Resource;

use sake_gdi32_core::outline::{arcs, boxes, draw, lines, polys};
use sake_gdi32_core::drawing::{self, blend, dib, flood, gradient, shaped, transfer};
use super::draw::{blitting, recording, pixelwise, clipping, drawing_lent};
use sake_gdi32_core::clipping;
use sake_gdi32_core::dc::flushing;
use sake_gdi32_core::dibsection::calls::{CreateDibSection, Sections};
use super::deletion::{deleting, freeing};
use super::making::selection;
use sake_gdi32_core::selecting::calls as calls_select;
use sake_gdi32_core::{colortable, freeing as freed, pixels};
use self::colors::color_tables;

mod colors;
use super::pen;
use super::attrs::dcs;
use sake_gdi32_core::tools::calls;
use sake_geom::Size;
use super::surface::{Depth, Layout};
use super::{Bitmap, DcState, Dib, Hgdi, Object};
use sake::end::End;
use sake::guest::{PageLen, Va, host_len};
use sake::win::api::{Api, api, unsupported};
use sake::win::abi::{self, Guest};
use sake::win::state;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// 実装している gdi32 の関数。
pub static APIS: [Api; 58] = [
    api!(Gdi32, "CreateCompatibleDC", pure(selection) calls_select::create_compatible_dc),
    api!(Gdi32, "DeleteDC", step(deleting) freed::dc::DeleteDc),
    api!(Gdi32, "CreateDIBSection", step(sections) CreateDibSection),
    api!(Gdi32, "SelectObject", step(selection) freed::Freeing<calls_select::SelectObject>),
    api!(Gdi32, "DeleteObject", step(freeing) freed::Freeing<freed::DeleteObject>),
    api!(Gdi32, "CreateSolidBrush", pure(pen::tools) calls::create_solid_brush),
    api!(Gdi32, "CreateHatchBrush", pure(pen::tools) calls::create_hatch_brush),
    api!(Gdi32, "PatBlt", pure(drawing_lent) drawing::pat_blt),
    api!(Gdi32, "ExtFloodFill", pure(drawing_lent) flood::ext_flood_fill),
    api!(Gdi32, "FloodFill", pure(drawing_lent) flood::flood_fill),
    api!(Gdi32, "PolyPolyline", narrow pure(drawing_lent) lines::poly_polyline),
    api!(Gdi32, "SetPixelV", narrow pure(pixelwise) pixels::set_pixel_v),
    api!(Gdi32, "BitBlt", pure(blitting) transfer::bit_blt),
    api!(Gdi32, "MaskBlt", narrow pure(blitting) shaped::mask_blt),
    api!(Gdi32, "PlgBlt", narrow pure(blitting) shaped::plg_blt),
    api!(Gdi32, "GdiGradientFill", pure(blitting) gradient::gradient_fill),
    api!(Gdi32, "StretchBlt", pure(blitting) transfer::stretch_blt),
    api!(Gdi32, "StretchDIBits", narrow pure(blitting) dib::stretch_di_bits),
    api!(Gdi32, "SetDIBitsToDevice", narrow pure(blitting) dib::set_di_bits_to_device),
    api!(Gdi32, "LineTo", pure(recording) lines::line_to),
    api!(Gdi32, "Rectangle", pure(drawing_lent) boxes::rectangle),
    api!(Gdi32, "Ellipse", pure(drawing_lent) boxes::ellipse),
    api!(Gdi32, "Arc", narrow pure(drawing_lent) arcs::arc),
    api!(Gdi32, "ArcTo", narrow pure(drawing_lent) arcs::arc_to),
    api!(Gdi32, "AngleArc", narrow pure(drawing_lent) arcs::angle_arc),
    api!(Gdi32, "Chord", narrow pure(drawing_lent) arcs::chord),
    api!(Gdi32, "Pie", narrow pure(drawing_lent) arcs::pie),
    api!(Gdi32, "RoundRect", pure(drawing_lent) boxes::round_rect),
    api!(Gdi32, "Polygon", pure(drawing_lent) polys::polygon),
    api!(Gdi32, "Polyline", pure(drawing_lent) lines::polyline),
    api!(Gdi32, "PolyBezier", narrow pure(drawing_lent) polys::poly_bezier),
    api!(Gdi32, "PolyBezierTo", narrow pure(drawing_lent) polys::poly_bezier_to),
    api!(Gdi32, "PolyPolygon", narrow pure(drawing_lent) polys::poly_polygon),
    api!(Gdi32, "PolylineTo", narrow pure(drawing_lent) lines::polyline_to),
    api!(Gdi32, "PolyDraw", narrow pure(drawing_lent) draw::poly_draw),
    api!(Gdi32, "GdiAlphaBlend", pure(blitting) blend::alpha_blend),
    api!(Gdi32, "GdiTransparentBlt", pure(blitting) blend::transparent_blt),
    api!(Gdi32, "SetPixel", narrow pure(pixelwise) pixels::set_pixel),
    api!(Gdi32, "GetPixel", pure(pixelwise) pixels::get_pixel),
    api!(Gdi32, "GetMetaRgn", narrow pure(clipping) clipping::get_meta_rgn),
    api!(Gdi32, "GetRandomRgn", narrow pure(clipping) clipping::get_random_rgn),
    api!(Gdi32, "SetMetaRgn", narrow pure(clipping) clipping::set_meta_rgn),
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
    api!(Gdi32, "GdiFlush", pure(dcs) flushing::gdi_flush),
    api!(Gdi32, "SetDIBColorTable", narrow pure(color_tables) colortable::set_dib_color_table),
    api!(Gdi32, "GetDIBColorTable", narrow pure(color_tables) colortable::get_dib_color_table),
];

/// そのハンドルの DC の現在の状態。
pub(super) fn dc_ref_of<'a>(gdi: &'a Gdi, api: &'static str, handle: u32) -> Result<&'a DcState, End> {
    gdi.dc_ref(Hgdi(handle)).ok_or(unsupported(api, Gdi32Case::NotDc))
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
