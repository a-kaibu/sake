//! gdi32 の関数の表と、オブジェクトの関数 (DC、DIB セクション、ブラシ、選択、削除、色表)。
//! 描画の関数は [`super::draw`]。

use sake_num::{Absent, OrAbsent};
use sake::win::args::{Color, DataLength, Flags, Hdc, Number, Offset, RecordableDc};
use crate::colorref::ColorRef;
use crate::cases::Gdi32Case;
use sake::win::handles::Handle as KernelHandle;
use kome::Resource;

use super::draw::{gdi_alpha_blend, gdi_transparent_blt, bit_blt, mask_blt, plg_blt, gradient_fill, stretch_blt, stretch_di_bits, set_di_bits_to_device, line_to, rectangle, ellipse, round_rect, angle_arc, arc, arc_to, chord, pie, polygon, polyline, poly_bezier, poly_bezier_to, poly_polygon, polyline_to, gdi_flush, get_pixel, get_clip_box, poly_polyline, set_pixel_v, get_clip_rgn, ext_select_clip_rgn, fill_rgn, pt_visible, rect_visible, offset_clip_rgn, exclude_clip_rect, paint_rgn, invert_rgn, frame_rgn, intersect_clip_rect, pat_blt, select_clip_rgn, set_pixel};
use super::deletion::Deletion;
use sake_geom::Size;
use super::surface::{Depth, Layout, Quad};
use sake::win::pixels::Masks;
use super::{Bitmap, Brush, DcState, Dib, Hgdi, Life, Object, Surface};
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
    api!(Gdi32, "CreateCompatibleDC", portable create_compatible_dc),
    api!(Gdi32, "DeleteDC", portable delete_dc),
    api!(Gdi32, "CreateDIBSection", create_dib_section),
    api!(Gdi32, "SelectObject", portable select_object),
    api!(Gdi32, "DeleteObject", portable delete_object),
    api!(Gdi32, "CreateSolidBrush", portable create_solid_brush),
    api!(Gdi32, "CreateHatchBrush", portable create_hatch_brush),
    api!(Gdi32, "PatBlt", portable pat_blt),
    api!(Gdi32, "PolyPolyline", poly_polyline),
    api!(Gdi32, "SetPixelV", set_pixel_v),
    api!(Gdi32, "BitBlt", portable bit_blt),
    api!(Gdi32, "MaskBlt", mask_blt),
    api!(Gdi32, "PlgBlt", plg_blt),
    api!(Gdi32, "GdiGradientFill", gradient_fill),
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
    api!(Gdi32, "GdiAlphaBlend", gdi_alpha_blend),
    api!(Gdi32, "GdiTransparentBlt", gdi_transparent_blt),
    api!(Gdi32, "SetPixel", set_pixel),
    api!(Gdi32, "GetPixel", portable get_pixel),
    api!(Gdi32, "GetClipBox", get_clip_box),
    api!(Gdi32, "IntersectClipRect", portable intersect_clip_rect),
    api!(Gdi32, "PtVisible", pt_visible),
    api!(Gdi32, "RectVisible", portable rect_visible),
    api!(Gdi32, "OffsetClipRgn", offset_clip_rgn),
    api!(Gdi32, "ExcludeClipRect", portable exclude_clip_rect),
    api!(Gdi32, "SelectClipRgn", portable select_clip_rgn),
    api!(Gdi32, "ExtSelectClipRgn", ext_select_clip_rgn),
    api!(Gdi32, "GetClipRgn", portable get_clip_rgn),
    api!(Gdi32, "FillRgn", fill_rgn),
    api!(Gdi32, "PaintRgn", paint_rgn),
    api!(Gdi32, "InvertRgn", invert_rgn),
    api!(Gdi32, "FrameRgn", frame_rgn),
    api!(Gdi32, "GdiFlush", gdi_flush),
    api!(Gdi32, "SetDIBColorTable", set_dib_color_table),
    api!(Gdi32, "GetDIBColorTable", get_dib_color_table),
];

/// BITMAPINFOHEADER の大きさ。
pub(super) const HEADER_LEN: usize = 40;
/// DIB_RGB_COLORS。
pub(super) const DIB_RGB_COLORS: u32 = 0;
/// BI_RGB。
pub(super) const BI_RGB: u32 = 0;

/// BI_BITFIELDS (16 ビットの画素のマスクが見出しに続く)。
pub(super) const BI_BITFIELDS: u32 = 3;

/// そのハンドルの DC の現在の状態。
pub(super) fn dc_ref_of<'a>(gdi: &'a Gdi, api: &'static str, handle: u32) -> Result<&'a DcState, End> {
    gdi.dc_ref(Hgdi(handle)).ok_or(unsupported(api, Gdi32Case::NotDc))
}

/// NULL (画面)、画面かウィンドウの DC と互換の、既定のビットマップと白いブラシを選んだ DC を作り、そのハンドルを返す。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn create_compatible_dc(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    // 画面とウィンドウの DC は同じ 32 ビットの形式なので、NULL (画面) と同じ DC を作る。
    if dc.0 != 0 && dc_ref_of(ctx.dll(), "CreateCompatibleDC", dc.0)?.bitmap().is_some() {
        return Err(unsupported("CreateCompatibleDC", Gdi32Case::CompatibleWithMemoryDc));
    }
    let state = ctx.dll().new_dc(Surface::Bitmap(ctx.dll().default_bitmap()), None);
    let handle = ctx.dll_mut().insert(Object::Dc(state)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: DC でないか、ウィンドウの DC (ReleaseDC・EndPaint で返す)なら `End`
/// - 後: CreateDCA の表示の装置の DC は、作ったままなら消して TRUE、ReleaseDC の後なら残して FALSE (最後のエラーは変えない) @test(sake::guests createdc::the_default_host_matches_windows)。もう消した DC は最後のエラーを変えずに FALSE @test(sake::guests gdirandom::the_default_host_matches_windows)。他は選んでいたビットマップを放し、DC を消して TRUE。WMF の DC は ERROR_INVALID_HANDLE で FALSE、EMF の DC は消して TRUE @test(sake::guests gdimetafile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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

/// 見出しの 32 ビットの語。
pub(super) fn header_word(header: &[u8], at: usize) -> u32 {
    sake_raster::pixels::read_le(header, sake_raster::geom::Span { start: at, len: 4 }).absent(Absent::PastEnd, 0)
}

/// BITMAPINFOHEADER の biWidth と biHeight (負の高さは上から下の行順)。
pub(super) fn header_extent(header: &[u8]) -> Size<i32> {
    Size { width: header_word(header, 4).cast_signed(), height: header_word(header, 8).cast_signed() }
}

/// # 契約
/// - 拒む: 色表のあるビット数 (1・4・8) の DIB_PAL_COLORS、ファイルの写像、読めない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、1・4・8・16・24・32 以外のビット数、BI_RGB でも 16 ビットの BI_BITFIELDS でもない圧縮、5-6-5 でないマスク、形の作れない大きさ、ビット数の色表を超える色の数、書けない ppvBits なら `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 範囲の外の使い方 (2 以上) は ppvBits へ NULL を書いて ERROR_INVALID_PARAMETER で NULL。他はページの境へ揃えた読み書きできるゲストのメモリを確保し、ppvBits へその場所を書いて、DIB のビットマップを作りハンドルを返す。色表の無いビット数の DIB_PAL_COLORS は DIB_RGB_COLORS と同じ (Windows 実機 guest/dibpal.golden) @test(sake::guests dibpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しを読むために借りる。確保した後で ppvBits を書けなければ確保を戻してから止まる。オブジェクトが尽きれば確保したメモリが残る
/// - 順序: メモリを確保してから ppvBits を書き、その後でビットマップを作る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Number, Va, KernelHandle, Offset)) -> Result<Reply, End>)]
fn create_dib_section(ctx: &mut Ctx<'_, '_, Gdi>, (_dc, info, usage, bits_out, section, _offset): (Hdc, Va, Number, Va, KernelHandle, Offset)) -> Result<Reply, End> {
    const API: &str = "CreateDIBSection";
    let usage = dib_usage(usage.0);
    if usage == DibUsage::Invalid {
        if bits_out.get() != 0 {
            abi::write_bytes(ctx.core().process, ctx.env(), bits_out, &0u32.to_le_bytes()).or_unsupported(API, Gdi32Case::UnwritableBitsPointer)?;
        }
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if section.0 != 0 {
        return Err(unsupported(API, Gdi32Case::FileMapping));
    }
    let header = abi::read_vec(ctx.core().process, ctx.env(), info, HEADER_LEN).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
    if header_word(&header, 0) != 40 {
        return Err(unsupported(API, Gdi32Case::OtherInfoHeader));
    }
    let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
    if u16::from_le_bytes([planes_low, planes_high]) != 1 {
        return Err(unsupported(API, Gdi32Case::PlanesNotOne));
    }
    let bits = u16::from_le_bytes([bits_low, bits_high]);
    let compression = header_word(&header, 16);
    let depth = if compression == BI_RGB {
        Depth::from_bits(bits).ok_or(unsupported(API, Gdi32Case::OtherBitCount))?
    } else if compression == BI_BITFIELDS && bits == 16 {
        // 5-6-5 のマスクだけを扱う。マスクは見出しに続く 3 DWORD。
        let masks = abi::read_vec(ctx.core().process, ctx.env(), info.checked_add(40).ok_or(unsupported(API, Gdi32Case::UnreadableBitmapInfo))?, 12).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
        if masks != Masks::RGB565.bitfields() {
            return Err(unsupported(API, Gdi32Case::MaskNot565));
        }
        Depth::Rgb565
    } else {
        return Err(unsupported(API, Gdi32Case::OtherCompressionNot16Bitfields));
    };
    let width = header_word(&header, 4).cast_signed();
    let height = header_word(&header, 8).cast_signed();
    if no_pixels(width, height) {
        // 画素の無い大きさは ppvBits へ NULL を書いて NULL を返し、最後のエラーを変えない (guest/dibdevice.golden の section.*)。
        if bits_out.get() != 0 && abi::write_bytes(ctx.core().process, ctx.env(), bits_out, &0u32.to_le_bytes()).or_none()?.is_none() {
            return Err(unsupported(API, Gdi32Case::UnwritableBitsPointer));
        }
        return Ok(Reply::Return(0));
    }
    let layout = Layout::new(Size { width, height }, depth).ok_or(unsupported(API, Gdi32Case::DibBadSize))?;
    let palette = match depth {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 if usage == DibUsage::Palette => return Err(unsupported(API, Gdi32Case::DibPalColors)),
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
            let used = header_word(&header, 32);
            let cap = 1u32 << depth.bits();
            let count = if used == 0 { cap } else { used };
            if count > cap {
                return Err(unsupported(API, Gdi32Case::ColorsBeyondBitCount));
            }
            let table = info.checked_add(40).ok_or(unsupported(API, Gdi32Case::UnreadableBitmapInfo))?;
            let bytes = abi::read_vec(ctx.core().process, ctx.env(), table, host_len(count.saturating_mul(4))).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
            bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
        }
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => Vec::new(),
    };
    let bits = dib_bits(ctx, layout)?;
    if bits_out.get() != 0 && abi::write_bytes(ctx.core().process, ctx.env(), bits_out, &bits.get().to_le_bytes()).or_none()?.is_none() {
        ctx.free_pages(bits)?;
        return Err(unsupported(API, Gdi32Case::UnwritableBitsPointer));
    }
    Ok(Reply::Return(insert_dib(ctx, Dib { bits, mapped: dib_mapped(layout)?.get(), layout, palette })?.0))
}

/// 幅 `width`、高さ `height` (負なら上の行から) の DIB に画素が無いか (Windows 実機 guest/dibdevice.golden の section.*)。
///
/// # 契約
/// - 後: 幅が 0 以下か、高さが 0 なら真 @test(sake::guests dibdevice::the_default_host_matches_windows) @kani(gdi_dib_without_pixels)
///
/// 篩型で絞らない: 大きさはどの値でも (0 と比べるだけ)
#[must_use]
pub const fn no_pixels(width: i32, height: i32) -> bool {
    width <= 0 || height == 0
}

/// SelectObject の、DC とオブジェクトの中身を見る前に決まること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// 最後のエラーを書いて NULL を返す。
    Fail(WinError),
    /// 消したオブジェクト: 消した DC でも、最後のエラーを変えずに NULL を返す。
    Gone,
    /// 生きている DC なら、何も選ばず最後のエラーも変えずに NULL を返す。
    Nothing,
    /// オブジェクトを DC に選ぶ。
    Select,
}

/// DC `dc` (`dead` は DeleteDC で消したもの) へオブジェクト `object` (`font` はフォント、`gone` は消したもの) を選ぶときに、先に決まること。
///
/// # 契約
/// - 後: フォントを NULL の DC に選べば ERROR_INVALID_HANDLE (guest/fontselect.golden の null.dc)、NULL でない DC に消したオブジェクトなら `Gone` (guest/gdirandom.golden)、消した DC は ERROR_INVALID_PARAMETER (dead.dc)、NULL のオブジェクトは `Nothing` (guest/dibdevice.golden の select.null)、他は `Select` @kani(gdi_select_choice) @test(sake::guests fontselect::the_default_host_matches_windows) @test(sake::guests dibdevice::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (0 と比べるだけ)
#[must_use]
pub const fn choice(dc: u32, dead: bool, object: u32, font: bool, gone: bool) -> Choice {
    if dc == 0 && font {
        Choice::Fail(WinError::INVALID_HANDLE)
    } else if dc != 0 && gone {
        Choice::Gone
    } else if dead {
        Choice::Fail(WinError::INVALID_PARAMETER)
    } else if object == 0 {
        Choice::Nothing
    } else {
        Choice::Select
    }
}

/// CreateDIBSection の使い方 (iUsage)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DibUsage {
    /// DIB_RGB_COLORS: 色表は RGBQUAD。
    Rgb,
    /// DIB_PAL_COLORS: 色表は DC のパレットの番号。
    Palette,
    /// 範囲の外 (2 以上): ppvBits へ NULL を書き、ERROR_INVALID_PARAMETER で失敗する。
    Invalid,
}

/// DIB_PAL_COLORS。
const DIB_PAL_COLORS: u32 = 1;

/// CreateDIBSection の使い方を分ける (Windows 実機 guest/dibpal.golden)。
///
/// # 契約
/// - 後: 0 は `Rgb`、1 は `Palette`、他は `Invalid` @kani(gdi_dib_usage)
///
/// 篩型で絞らない: 使い方はどの値でも (範囲で分けるだけ)
#[must_use]
pub const fn dib_usage(usage: u32) -> DibUsage {
    match usage {
        DIB_RGB_COLORS => DibUsage::Rgb,
        DIB_PAL_COLORS => DibUsage::Palette,
        _ => DibUsage::Invalid,
    }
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保した後で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<(Hgdi, Va), End>)]
pub fn strip_dib(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, width: u32, height: u32) -> Result<(Hgdi, Va), End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保した後で書けなければ確保を戻してから止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で解放の途中で止まる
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

/// # 契約
/// - 拒む: DC でない (フォントを NULL の DC に選ぶ他)、選べないハンドル (作ったパレット・色空間を含む)、ウィンドウの DC へのビットマップなら `End`
/// - 後: ビットマップなら前のビットマップを放して新しいものを DC に選び、ブラシ・ペン・フォントなら DC のブラシ・ペン・フォントを替え、前に選んでいたもののハンドルを返す (ペンは初め BLACK_PEN、フォントは初め SYSTEM_FONT。最後のエラーは変えない)。消したものと別の DC に選んであるビットマップは選ばずに NULL、選んだまま消したビットマップを外すと作ったときのビットマップ、フォントを NULL の DC に選べば ERROR_INVALID_HANDLE で NULL、DeleteDC で消した DC なら ERROR_INVALID_PARAMETER で NULL、標準のパレットは ERROR_INVALID_FUNCTION で NULL、NULL のオブジェクトは何も選ばず最後のエラーも変えずに NULL @test(the_gdi_scenario_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(sake::guests fontselect::the_default_host_matches_windows) @test(sake::guests dibdevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
/// - 順序: 新しいビットマップを予約してから保存中でない前のものを放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Hgdi)) -> Result<Reply, End>)]
fn select_object(ctx: &mut Ctx<'_, '_, Gdi>, (dc, object): (Hdc, Hgdi)) -> Result<Reply, End> {
    const API: &str = "SelectObject";
    let font = matches!(ctx.dll().get(Hgdi(object.0)), Some(Object::Font(..)));
    let choice = choice(dc.0, ctx.dll().is_dead_dc(Hgdi(dc.0)), object.0, font, ctx.dll().is_deleted(Hgdi(object.0)));
    match choice {
        Choice::Fail(error) => return ctx.fail(error, 0),
        Choice::Gone => return Ok(Reply::Return(0)),
        Choice::Nothing | Choice::Select => {}
    }
    dc_ref_of(ctx.dll(), API, dc.0)?;
    if choice == Choice::Nothing {
        return Ok(Reply::Return(0));
    }
    let (object, dc) = (Hgdi(object.0), Hgdi(dc.0));
    // 標準のパレットは選べず、ERROR_INVALID_FUNCTION で NULL (guest/fontselect.golden の memory.stock15)。
    if ctx.dll().is_stock(object) && matches!(ctx.dll().get(object), Some(Object::Palette(..))) {
        return ctx.fail(WinError::INVALID_FUNCTION, 0);
    }
    let refused = match ctx.dll().get(object) {
        Some(Object::Bitmap(Bitmap::Artwork(_), _)) => return Err(unsupported(API, Gdi32Case::ArtworkPixels)),
        Some(Object::Bitmap(_, Some(owner))) if *owner != dc => return Ok(Reply::Return(0)),
        Some(Object::Bitmap(..)) => unsupported(API, Gdi32Case::BitmapIntoWindowDc),
        Some(Object::Brush(_) | Object::Pen(_) | Object::Font(_, Life::Live)) => state("選んだ DC が無い"),
        // 消したフォントと色空間は選べず、NULL を返して最後のエラーを変えない (guest/fontselect.golden と guest/colorsp.golden の deleted.select)。
        Some(Object::Font(_, Life::Deleted) | Object::ColorSpace(_, Life::Deleted)) => return Ok(Reply::Return(0)),
        Some(Object::Palette(..)) => return Err(unsupported(API, Gdi32Case::SelectedPalette)),
        Some(Object::ColorSpace(_, Life::Live)) => return super::colorspace::choose(ctx, API, dc.0, object.0),
        Some(Object::Dc(_) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => return Err(unsupported(API, Gdi32Case::UnselectableHandle)),
    };
    let old = ctx.dll_mut().pick(dc, object).ok_or(refused)?;
    release_orphans(ctx)?;
    Ok(Reply::Return(old.0))
}

/// 選んだまま消したもののうち、選んでいる DC が無くなったものを消し、DIB の画素のメモリを返す。
///
/// # 契約
/// - 後: [`Gdi::orphans`] で消し、そのメモリを解放する @test(sake::guests gdirandom::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消した後でメモリの解放が止まる
/// - 順序: オブジェクトを消してからメモリを解放する
#[flux_rs::spec(fn(&mut Ctx<Gdi>) -> Result<(), End>)]
pub(super) fn release_orphans(ctx: &mut Ctx<'_, '_, Gdi>) -> Result<(), End> {
    for bits in ctx.dll_mut().orphans() {
        ctx.free_pages(bits)?;
    }
    Ok(())
}

/// # 契約
/// - 拒む: DC のハンドル、DC に選んであるパレットなら `End`
/// - 後: 標準のオブジェクトなら消さずに TRUE、作ったフォントは消したもの (GetObjectType は OBJ_FONT のまま、選べない) にして TRUE、無いハンドル、消したフォントなら FALSE (最後のエラーは変えない)。DC に選んであるペン・ブラシ・ビットマップは、選んでいる DC が無くなるまで残して TRUE @test(sake::guests gdirandom::the_default_host_matches_windows)。他は消して、DIB ならそのメモリを解放して TRUE @test(the_gdi_scenario_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(the_fonts_scenario_translated_matches_windows) @test(sake::guests fontselect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消した後でメモリの解放が止まる
/// - 順序: オブジェクトを消してからメモリを解放する
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hgdi,)) -> Result<Reply, End>)]
pub fn delete_object(ctx: &mut Ctx<'_, '_, Gdi>, (object,): (Hgdi,)) -> Result<Reply, End> {
    const API: &str = "DeleteObject";
    let object = Hgdi(object.0);
    match ctx.dll().deletion(object) {
        Deletion::Refuse(case) => return Err(unsupported(API, case)),
        Deletion::Missing => return Ok(Reply::Return(FALSE)),
        Deletion::Untouched => return Ok(Reply::Return(TRUE)),
        Deletion::Keep => {
            ctx.dll_mut().keep_deleted(object);
            return Ok(Reply::Return(TRUE));
        }
        Deletion::Doom => {
            ctx.dll_mut().doom(object);
            return Ok(Reply::Return(TRUE));
        }
        Deletion::Destroy => {
            ctx.dll_mut().remove(object);
            return Ok(Reply::Return(FALSE));
        }
        Deletion::Remove => {}
    }
    if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = ctx.dll_mut().remove(object) {
        ctx.free_pages(dib.bits)?;
    }
    Ok(Reply::Return(TRUE))
}

/// その色の単色のブラシを作り、ハンドルを返す。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Color,)) -> Result<Reply, End>)]
fn create_solid_brush(ctx: &mut Ctx<'_, '_, Gdi>, (color,): (Color,)) -> Result<Reply, End> {
    solid_brush(ctx, color.0)
}

/// 網かけのブラシを作りハンドルを返す。負の形は NULL、6 も作れる (guest/gdihatch.golden)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Flags, Color)) -> Result<Reply, End>)]
fn create_hatch_brush(ctx: &mut Ctx<'_, '_, Gdi>, (style, color): (Flags, Color)) -> Result<Reply, End> {
    if style.0.cast_signed() < 0 {
        return Ok(Reply::Return(0));
    }
    let handle = ctx.dll_mut().insert(Object::Brush(Brush::Hatch(ColorRef::new(color.0), style.0))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// COLORREF の色の単色のブラシを作る。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: その色の単色のブラシを作り、ハンドルを返す @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<Reply, End>)]
pub(super) fn solid_brush(ctx: &mut Ctx<'_, '_, Gdi>, color: u32) -> Result<Reply, End> {
    let handle = ctx.dll_mut().insert(Object::Brush(Brush::Solid(ColorRef::new(color)))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// `len` 個の色表の、`start` から `count` 個の範囲。
///
/// # 契約
/// - 拒む: 色表の外に掛かれば `None`
/// - 後: `start` と `start + count` @kani(gdi_color_entries)
///
/// 篩型で絞らない: 番号はどの値でも (外は断る)
pub(super) fn entries_of(start: usize, count: usize, len: usize) -> Option<(usize, usize)> {
    start.checked_add(count).filter(|end| *end <= len).map(|end| (start, end))
}

/// DC が選んでいる 8 ビットの DIB の色表の範囲 `start..start + count`。
fn table_range(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, start: u32, count: u32) -> Result<(Hgdi, usize, usize), End> {
    let current = dc_ref_of(ctx.dll(), api, dc)?;
    let dib = ctx.dll().dib_of(current).ok_or(unsupported(api, Gdi32Case::DibWithoutColorTable))?;
    if !matches!(dib.layout.depth(), Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8) {
        return Err(unsupported(api, Gdi32Case::DibWithoutColorTable));
    }
    let (first, end) = entries_of(host_len(start), host_len(count), dib.palette.len()).ok_or(unsupported(api, Gdi32Case::RangeBeyondColorTable))?;
    Ok((current.bitmap().ok_or(state("DIB を選んだ DC のビットマップ"))?, first, end))
}

/// 色表の範囲を読んだ色で置き換え、`count` を返す。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, DataLength, Va)) -> Result<Reply, End>)]
fn set_dib_color_table(ctx: &mut Ctx<'_, '_, Gdi>, (dc, start, count, colors): (Hdc, Number, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "SetDIBColorTable";
    let (bitmap, first, end) = table_range(ctx, API, dc.0, start.0, count.0)?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), colors, end.saturating_sub(first).saturating_mul(4)).or_unsupported(API, Gdi32Case::UnreadableColor)?;
    let palette = ctx.dll_mut().palette_mut(bitmap).ok_or(state("色表が無い"))?;
    for (slot, quad) in palette.get_mut(first..end).ok_or(state("色表の範囲"))?.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *slot = Quad::from_bytes(*quad);
    }
    Ok(Reply::Return(count.0))
}

/// # 契約
/// - 拒む: DC でない、ウィンドウか画面の DC、範囲が `table_range` の拒むものか、既定のビットマップの色表の外から始まる範囲、書けない出力先なら `End`
/// - 後: 色表の範囲を RGBQUAD の並びで書き、`count` を返す。`count` が 0 なら 0 を返し、最後のエラーは変えない。装置のビットマップと色表の無い DIB (16・24・32 ビット) は ERROR_INVALID_HANDLE で 0。
///   既定のビットマップは黒と白の 2 色まで (数もその残りまでに切る) @test(sake::guests compatbits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, DataLength, Va)) -> Result<Reply, End>)]
fn get_dib_color_table(ctx: &mut Ctx<'_, '_, Gdi>, (dc, start, count, colors): (Hdc, Number, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetDIBColorTable";
    let current = dc_ref_of(ctx.dll(), API, dc.0)?;
    let selected = current.bitmap().and_then(|bitmap| ctx.dll().bitmap(bitmap));
    let tableless = match selected {
        Some(Bitmap::Device(_) | Bitmap::Artwork(_)) => true,
        Some(Bitmap::Dib(dib)) => matches!(dib.layout.depth(), Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32),
        Some(Bitmap::Default) | None => false,
    };
    if count.0 == 0 && selected.is_some() {
        return Ok(Reply::Return(0));
    }
    if tableless {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if matches!(selected, Some(Bitmap::Default)) {
        let rest = super::device::MONO_TABLE.get(host_len(start.0)..).filter(|rest| !rest.is_empty()).ok_or(unsupported(API, Gdi32Case::RangeBeyondColorTable))?;
        let written: Vec<u8> = rest.iter().take(host_len(count.0)).flat_map(|quad| quad.bytes()).collect();
        let colors_written = sake::guest::len32(written.len() / 4).ok_or(state("色表の長さ"))?;
        abi::write_bytes(ctx.core().process, ctx.env(), colors, &written).or_unsupported(API, Gdi32Case::UnwritableOut)?;
        return Ok(Reply::Return(colors_written));
    }
    let (bitmap, first, end) = table_range(ctx, API, dc.0, start.0, count.0)?;
    let palette = match ctx.dll().bitmap(bitmap) {
        Some(Bitmap::Dib(dib)) => dib.palette.get(first..end).ok_or(state("色表の範囲"))?.to_vec(),
        Some(Bitmap::Default | Bitmap::Device(_) | Bitmap::Artwork(_)) | None => return Err(state("色表が無い")),
    };
    let bytes: Vec<u8> = palette.iter().flat_map(|quad| quad.bytes()).collect();
    abi::write_bytes(ctx.core().process, ctx.env(), colors, &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(count.0))
}
