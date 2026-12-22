//! gdi32 の関数の表と、オブジェクトの関数 (DC、DIB セクション、ブラシ、選択、削除、色表)。
//! 描画の関数は [`super::draw`]。

use crate::win::cases::Gdi32Case;
use kome::Resource;

use super::blend::{gdi_alpha_blend, gdi_transparent_blt};
use super::draw::{bit_blt, mask_blt, plg_blt, gradient_fill, stretch_blt, stretch_di_bits, set_di_bits_to_device, line_to, rectangle, ellipse, round_rect, arc, arc_to, chord, pie, polygon, polyline, poly_bezier, poly_bezier_to, poly_polygon, polyline_to, gdi_flush, get_pixel, get_clip_box, get_clip_rgn, ext_select_clip_rgn, fill_rgn, pt_visible, rect_visible, offset_clip_rgn, exclude_clip_rect, paint_rgn, invert_rgn, frame_rgn, intersect_clip_rect, pat_blt, select_clip_rgn, set_pixel, set_viewport_org_ex, set_window_org_ex};
use super::surface::{Depth, Layout, Quad, Rgb, from_raw};
use crate::win::pixels::Masks;
use super::{Bitmap, Brush, DcState, Dib, Hgdi, Life, Object, Surface};
use crate::end::End;
use crate::win::error::WinError;
use crate::guest::{PageLen, Va, host_len};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::abi::{self, Guest};
use crate::win::{Reply, state};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// 実装している gdi32 の関数。
pub static APIS: [Api; 52] = [
    api!(Gdi32, "CreateCompatibleDC", create_compatible_dc),
    api!(Gdi32, "DeleteDC", delete_dc),
    api!(Gdi32, "CreateDIBSection", create_dib_section),
    api!(Gdi32, "SelectObject", select_object),
    api!(Gdi32, "DeleteObject", delete_object),
    api!(Gdi32, "CreateSolidBrush", create_solid_brush),
    api!(Gdi32, "CreateHatchBrush", create_hatch_brush),
    api!(Gdi32, "CreateDIBPatternBrushPt", create_dib_pattern_brush_pt),
    api!(Gdi32, "PatBlt", pat_blt),
    api!(Gdi32, "BitBlt", bit_blt),
    api!(Gdi32, "MaskBlt", mask_blt),
    api!(Gdi32, "PlgBlt", plg_blt),
    api!(Gdi32, "GdiGradientFill", gradient_fill),
    api!(Gdi32, "StretchBlt", stretch_blt),
    api!(Gdi32, "StretchDIBits", stretch_di_bits),
    api!(Gdi32, "SetDIBitsToDevice", set_di_bits_to_device),
    api!(Gdi32, "LineTo", line_to),
    api!(Gdi32, "Rectangle", rectangle),
    api!(Gdi32, "Ellipse", ellipse),
    api!(Gdi32, "Arc", arc),
    api!(Gdi32, "ArcTo", arc_to),
    api!(Gdi32, "Chord", chord),
    api!(Gdi32, "Pie", pie),
    api!(Gdi32, "RoundRect", round_rect),
    api!(Gdi32, "Polygon", polygon),
    api!(Gdi32, "Polyline", polyline),
    api!(Gdi32, "PolyBezier", poly_bezier),
    api!(Gdi32, "PolyBezierTo", poly_bezier_to),
    api!(Gdi32, "PolyPolygon", poly_polygon),
    api!(Gdi32, "PolylineTo", polyline_to),
    api!(Gdi32, "GdiAlphaBlend", gdi_alpha_blend),
    api!(Gdi32, "GdiTransparentBlt", gdi_transparent_blt),
    api!(Gdi32, "SetPixel", set_pixel),
    api!(Gdi32, "GetPixel", get_pixel),
    api!(Gdi32, "GetClipBox", get_clip_box),
    api!(Gdi32, "SetViewportOrgEx", set_viewport_org_ex),
    api!(Gdi32, "SetWindowOrgEx", set_window_org_ex),
    api!(Gdi32, "IntersectClipRect", intersect_clip_rect),
    api!(Gdi32, "PtVisible", pt_visible),
    api!(Gdi32, "RectVisible", rect_visible),
    api!(Gdi32, "OffsetClipRgn", offset_clip_rgn),
    api!(Gdi32, "ExcludeClipRect", exclude_clip_rect),
    api!(Gdi32, "SelectClipRgn", select_clip_rgn),
    api!(Gdi32, "ExtSelectClipRgn", ext_select_clip_rgn),
    api!(Gdi32, "GetClipRgn", get_clip_rgn),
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

/// # 契約
/// - 拒む: DC でないハンドルなら `End`
/// - 後: そのハンドルの DC の現在の状態
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Gdi, &str, u32) -> Result<&DcState, End>)]
pub(super) fn dc_ref_of<'a>(gdi: &'a Gdi, api: &'static str, handle: u32) -> Result<&'a DcState, End> {
    gdi.dc_ref(Hgdi(handle)).ok_or(unsupported(api, Gdi32Case::NotDc))
}

/// # 契約
/// - 拒む: メモリ DC と互換の DC か DC でないハンドルなら `End`。DC を作れなければ `Limit(Objects)`
/// - 後: NULL (画面)、画面かウィンドウの DC と互換の、既定のビットマップと白いブラシを選んだ DC を作り、そのハンドルを返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_compatible_dc(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    // 画面とウィンドウの DC は同じ 32 ビットの形式なので、NULL (画面) と同じ DC を作る。
    if dc != 0 && dc_ref_of(ctx.dll(), "CreateCompatibleDC", dc)?.bitmap().is_some() {
        return Err(unsupported("CreateCompatibleDC", Gdi32Case::CompatibleWithMemoryDc));
    }
    let state = ctx.dll().new_dc(Surface::Bitmap(ctx.dll().default_bitmap()), None);
    let handle = ctx.dll_mut().insert(Object::Dc(state)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: DC でないか、ウィンドウの DC (ReleaseDC・EndPaint で返す)、消した表示の装置の DC (測っていない) なら `End`
/// - 後: CreateDCA の表示の装置の DC は、作ったままなら消して TRUE、ReleaseDC の後なら残して FALSE (最後のエラーは変えない) @test(sake::guests createdc::the_default_host_matches_windows)。他は選んでいたビットマップを放し、DC を消して TRUE
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn delete_dc(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    match ctx.dll().display(Hgdi(dc)).map(super::display::delete_answer) {
        Some(super::display::Delete::Unmeasured) => return Err(unsupported("DeleteDC", Gdi32Case::DeletedDisplayDc)),
        Some(super::display::Delete::Refuse) => return Ok(Reply::Return(0)),
        Some(super::display::Delete::Remove) => {
            ctx.dll_mut().delete_display(Hgdi(dc));
            return Ok(Reply::Return(TRUE));
        }
        None => {}
    }
    dc_ref_of(ctx.dll(), "DeleteDC", dc)?.bitmap().ok_or(unsupported("DeleteDC", Gdi32Case::WindowDcReleasable))?;
    ctx.dll_mut().retire_dc(Hgdi(dc));
    Ok(Reply::Return(TRUE))
}

/// 見出しの 32 ビットの語。
///
/// # 契約
/// - 後: `at` からの 4 バイトの小さい端の語。見出しを超えれば 0
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], usize) -> u32)]
pub(super) fn header_word(header: &[u8], at: usize) -> u32 {
    header.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// # 契約
/// - 拒む: 色表のあるビット数 (1・4・8) の DIB_PAL_COLORS、ファイルの写像、読めない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、1・4・8・16・24・32 以外のビット数、BI_RGB でも 16 ビットの BI_BITFIELDS でもない圧縮、5-6-5 でないマスク、形の作れない大きさ、ビット数の色表を超える色の数、書けない ppvBits なら `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 範囲の外の使い方 (2 以上) は ppvBits へ NULL を書いて ERROR_INVALID_PARAMETER で NULL。他はページの境へ揃えた読み書きできるゲストのメモリを確保し、ppvBits へその場所を書いて、DIB のビットマップを作りハンドルを返す。色表の無いビット数の DIB_PAL_COLORS は DIB_RGB_COLORS と同じ (Windows 実機 guest/dibpal.golden) @test(sake::guests dibpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しを読むために借りる。確保した後で ppvBits を書けなければ確保を戻してから止まる。オブジェクトが尽きれば確保したメモリが残る
/// - 順序: メモリを確保してから ppvBits を書き、その後でビットマップを作る
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_dib_section(ctx: &mut Ctx<'_, '_, Gdi>, (_dc, info, usage, bits_out, section, _offset): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateDIBSection";
    let usage = dib_usage(usage);
    if usage == DibUsage::Invalid {
        if bits_out != 0 {
            abi::write_bytes(ctx.core().process, ctx.env(), Va::new(bits_out), &0u32.to_le_bytes()).or_unsupported(API, Gdi32Case::UnwritableBitsPointer)?;
        }
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if section != 0 {
        return Err(unsupported(API, Gdi32Case::FileMapping));
    }
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), HEADER_LEN).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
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
        let masks = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info.checked_add(40).ok_or(unsupported(API, Gdi32Case::UnreadableBitmapInfo))?), 12).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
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
        if bits_out != 0 && abi::write_bytes(ctx.core().process, ctx.env(), Va::new(bits_out), &0u32.to_le_bytes()).or_none()?.is_none() {
            return Err(unsupported(API, Gdi32Case::UnwritableBitsPointer));
        }
        return Ok(Reply::Return(0));
    }
    let layout = Layout::new(width, height, depth).ok_or(unsupported(API, Gdi32Case::DibBadSize))?;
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
            let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(table), host_len(count.saturating_mul(4))).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
            bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
        }
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => Vec::new(),
    };
    let bits = dib_bits(ctx, layout)?;
    if bits_out != 0 && abi::write_bytes(ctx.core().process, ctx.env(), Va::new(bits_out), &bits.get().to_le_bytes()).or_none()?.is_none() {
        super::needs::release_dib_bits(ctx, bits)?;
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
#[flux_rs::spec(fn(i32, i32) -> bool)]
#[must_use]
pub const fn no_pixels(width: i32, height: i32) -> bool {
    width <= 0 || height == 0
}

/// SelectObject の、DC とオブジェクトの中身を見る前に決まること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// 最後のエラーを書いて NULL を返す。
    Fail(WinError),
    /// 生きている DC なら、何も選ばず最後のエラーも変えずに NULL を返す。
    Nothing,
    /// オブジェクトを DC に選ぶ。
    Select,
}

/// DC `dc` (`dead` は DeleteDC で消したもの) へオブジェクト `object` (`font` はフォント) を選ぶときに、先に決まること。
///
/// # 契約
/// - 後: フォントを NULL の DC に選べば ERROR_INVALID_HANDLE (guest/fontselect.golden の null.dc)、消した DC は ERROR_INVALID_PARAMETER (dead.dc)、NULL のオブジェクトは `Nothing` (guest/dibdevice.golden の select.null)、他は `Select` @kani(gdi_select_choice) @test(sake::guests fontselect::the_default_host_matches_windows) @test(sake::guests dibdevice::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (0 と比べるだけ)
#[flux_rs::spec(fn(u32, bool, u32, bool) -> Choice)]
#[must_use]
pub const fn choice(dc: u32, dead: bool, object: u32, font: bool) -> Choice {
    if dc == 0 && font {
        Choice::Fail(WinError::INVALID_HANDLE)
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
#[flux_rs::spec(fn(u32) -> DibUsage)]
#[must_use]
pub const fn dib_usage(usage: u32) -> DibUsage {
    match usage {
        DIB_RGB_COLORS => DibUsage::Rgb,
        DIB_PAL_COLORS => DibUsage::Palette,
        _ => DibUsage::Invalid,
    }
}

/// DIB の画素のメモリの長さ (ページの倍数)。
///
/// # 契約
/// - 拒む: ページへ揃えるとあふれれば `Limit(BackingBytes)`
/// - 後: 並びのバイト数をページの境へ切り上げた長さ
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Layout) -> Result<PageLen, End>)]
fn dib_mapped(layout: Layout) -> Result<PageLen, End> {
    PageLen::covering(layout.bytes()).ok_or(End::Limit(Resource::BackingBytes))
}

/// DIB の画素のメモリを確保する (中身は 0)。
///
/// # 契約
/// - 拒む: 長さがあふれるか場所が尽きれば `Limit`
/// - 後: ページの境へ揃えた読み書きできるゲストのメモリの場所
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保の途中で止まる
fn dib_bits(ctx: &mut Ctx<'_, '_, Gdi>, layout: Layout) -> Result<Va, End> {
    super::needs::allocate_dib_bits(ctx, dib_mapped(layout)?)
}

/// DIB のビットマップを覚えてハンドルを返す。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: どの DC にも選んでいない DIB のビットマップのハンドル
/// - 変える: ctx
/// - 失敗: 何も変えない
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
pub(in crate::win) fn strip_dib(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, width: u32, height: u32) -> Result<(Hgdi, Va), End> {
    let layout = Layout::new(width.cast_signed(), height.cast_signed(), Depth::Rgb32).ok_or(unsupported(api, Gdi32Case::DibBadSize))?;
    let bits = dib_bits(ctx, layout)?;
    Ok((insert_dib(ctx, Dib { bits, mapped: dib_mapped(layout)?.get(), layout, palette: Vec::new() })?, bits))
}

/// 下から上の 24 ビットの DIB のビットマップを作り、上から下の行の B G R の画素 `bgr` を書く
/// (OleLoadPicture の絵。CreateDIBSection と同じ DIB で、行の終わりは 4 バイトへ揃える)。
///
/// # 契約
/// - 前: `bgr` は `width * height * 3` バイト @caller
/// - 拒む: 幅か高さが 0 か大きすぎる、画素の数が合わない、書けなければ `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 画素を下の行から書いた DIB のビットマップのハンドル @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保した後で書けなければ確保を戻してから止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, &[u8]) -> Result<Hgdi, End>)]
pub(crate) fn picture_dib(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, width: u32, height: u32, bgr: &[u8]) -> Result<Hgdi, End> {
    let wide = i32::try_from(width).map_err(|_| unsupported(api, Gdi32Case::PictureTooLarge))?;
    let high = i32::try_from(height).map_err(|_| unsupported(api, Gdi32Case::PictureTooLarge))?;
    let layout = Layout::new(wide, high, Depth::Rgb24).ok_or(unsupported(api, Gdi32Case::PictureZeroOrTooLarge))?;
    let row = host_len(width.checked_mul(3).ok_or(unsupported(api, Gdi32Case::PictureTooLarge))?);
    let stride = host_len(layout.stride());
    let mut bytes = vec![0u8; host_len(layout.bytes())];
    let rows = bgr.chunks_exact(row.max(1));
    if rows.len() != host_len(height) || !rows.remainder().is_empty() {
        return Err(state("絵の画素の数"));
    }
    for (line, target) in rows.rev().zip(bytes.chunks_exact_mut(stride.max(1))) {
        target.get_mut(..row).ok_or(state("DIB の行"))?.copy_from_slice(line);
    }
    let bits = dib_bits(ctx, layout)?;
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(bits.get()), &bytes).or_none()?.is_none() {
        super::needs::release_dib_bits(ctx, bits)?;
        return Err(state("DIB の画素を書けない"));
    }
    insert_dib(ctx, Dib { bits, mapped: dib_mapped(layout)?.get(), layout, palette: Vec::new() })
}

/// DC に選んでいない DIB のビットマップを消し、画素のメモリを解放する (IPicture の Release)。
///
/// # 契約
/// - 拒む: DIB のビットマップでない、または DC に選んであれば `End`
/// - 後: ビットマップを外し、画素のメモリを解放する @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 外した後で解放の途中で止まる
pub(crate) fn delete_dib(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, bitmap: Hgdi) -> Result<(), End> {
    let Some(Object::Bitmap(Bitmap::Dib(_), owner)) = ctx.dll().get(bitmap) else {
        return Err(unsupported(api, Gdi32Case::DeletedPictureBitmap));
    };
    if owner.is_some() {
        return Err(unsupported(api, Gdi32Case::PictureBitmapSelectedInDc));
    }
    if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = ctx.dll_mut().remove(bitmap) {
        super::needs::release_dib_bits(ctx, dib.bits)?;
    }
    Ok(())
}

/// # 契約
/// - 拒む: DC でない (フォントを NULL の DC に選ぶ他)、選べないハンドル (作ったパレット・色空間を含む)、選んだまま消したペン、別の DC に選んであるビットマップ、ウィンドウの DC へのビットマップなら `End`
/// - 後: ビットマップなら前のビットマップを放して新しいものを DC に選び、ブラシ・ペン・フォントなら DC のブラシ・ペン・フォントを替え、前に選んでいたもののハンドルを返す (ペンは初め BLACK_PEN、フォントは初め SYSTEM_FONT。最後のエラーは変えない)。消したフォントは選ばずに NULL、フォントを NULL の DC に選べば ERROR_INVALID_HANDLE で NULL、DeleteDC で消した DC なら ERROR_INVALID_PARAMETER で NULL、標準のパレットは ERROR_INVALID_FUNCTION で NULL、NULL のオブジェクトは何も選ばず最後のエラーも変えずに NULL @test(the_gdi_scenario_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(sake::guests fontselect::the_default_host_matches_windows) @test(sake::guests dibdevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
/// - 順序: 新しいビットマップを予約してから保存中でない前のものを放す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn select_object(ctx: &mut Ctx<'_, '_, Gdi>, (dc, object): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SelectObject";
    let font = matches!(ctx.dll().get(Hgdi(object)), Some(Object::Font(..)));
    let choice = choice(dc, ctx.dll().is_dead_dc(Hgdi(dc)), object, font);
    if let Choice::Fail(error) = choice {
        return ctx.fail(error, 0);
    }
    dc_ref_of(ctx.dll(), API, dc)?;
    if choice == Choice::Nothing {
        return Ok(Reply::Return(0));
    }
    let (object, dc) = (Hgdi(object), Hgdi(dc));
    // 標準のパレットは選べず、ERROR_INVALID_FUNCTION で NULL (guest/fontselect.golden の memory.stock15)。
    if ctx.dll().is_stock(object) && matches!(ctx.dll().get(object), Some(Object::Palette(_))) {
        return ctx.fail(WinError::INVALID_FUNCTION, 0);
    }
    let field: fn(&mut DcState) -> &mut Hgdi = match ctx.dll().get(object) {
        Some(Object::Bitmap(bitmap, owner)) => {
            if owner.is_some_and(|owner| owner != dc) {
                if matches!(bitmap, Bitmap::Dib(_)) {
                    return Err(unsupported(API, Gdi32Case::BitmapSelectedInOtherDc));
                }
                return Ok(Reply::Return(0));
            }
            let old = ctx.dll_mut().select_bitmap(dc, object).ok_or(unsupported(API, Gdi32Case::BitmapIntoWindowDc))?;
            return Ok(Reply::Return(old.0));
        }
        Some(Object::Brush(_)) => |state| &mut state.brush,
        Some(Object::Pen(_, Life::Live)) => |state| &mut state.pen,
        Some(Object::Pen(_, Life::Deleted)) => return Err(unsupported(API, Gdi32Case::DeletedSelectedPen)),
        Some(Object::Font(_, Life::Live)) => |state| &mut state.font,
        // 消したフォントは選べず、NULL を返して最後のエラーを変えない (guest/fontselect.golden の deleted.select)。
        Some(Object::Font(_, Life::Deleted)) => return Ok(Reply::Return(0)),
        Some(Object::Palette(_)) => return Err(unsupported(API, Gdi32Case::SelectedPalette)),
        Some(Object::Dc(_) | Object::ColorSpace(_) | Object::Region(_)) | None => return Err(unsupported(API, Gdi32Case::UnselectableHandle)),
    };
    let current = ctx.dll_mut().dc_state_mut(dc).ok_or(state("選んだ DC が無い"))?;
    let old = std::mem::replace(field(current), object);
    Ok(Reply::Return(old.0))
}

/// # 契約
/// - 拒む: DC のハンドル、DC に選んであるビットマップかブラシかパレットか色空間なら `End`
/// - 後: 標準のオブジェクトなら消さずに TRUE、作ったフォントは消したもの (GetObjectType は OBJ_FONT のまま、選べない) にして TRUE、無いハンドル、選んだまま消したペン、消したフォントなら FALSE (最後のエラーは変えない)。DC に選んであるペンは選んだまま消したものにして TRUE。他は消して、DIB ならそのメモリを解放して TRUE @test(the_gdi_scenario_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(the_fonts_scenario_translated_matches_windows) @test(sake::guests fontselect::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを消した後でメモリの解放が止まる
/// - 順序: オブジェクトを消してからメモリを解放する
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn delete_object(ctx: &mut Ctx<'_, '_, Gdi>, (object,): (u32,)) -> Result<Reply, End> {
    const API: &str = "DeleteObject";
    let object = Hgdi(object);
    if ctx.dll().is_stock(object) {
        // 標準のオブジェクトは消えず、TRUE を返す (Windows 実機)。
        return Ok(Reply::Return(TRUE));
    }
    // 借りたオブジェクトの型紙の枝から抜けると Flux が止まるので、止める理由を決めてから抜ける。
    let refusal = match ctx.dll().get(object) {
        None | Some(Object::Pen(_, Life::Deleted) | Object::Font(_, Life::Deleted)) => return Ok(Reply::Return(FALSE)),
        Some(Object::Dc(_)) => Some(unsupported(API, Gdi32Case::DcHandle)),
        Some(Object::Bitmap(_, selected)) => selected.map(|_| unsupported(API, Gdi32Case::BitmapSelectedInDc)),
        Some(Object::Brush(_)) => ctx.dll().brush_in_use(object).then(|| unsupported(API, Gdi32Case::BrushSelectedInDc)),
        Some(Object::Palette(_)) => ctx.dll().palette_in_use(object).then(|| unsupported(API, Gdi32Case::PaletteSelectedInDc)),
        Some(Object::Pen(_, Life::Live) | Object::Font(_, Life::Live) | Object::Region(_)) => None,
        Some(Object::ColorSpace(_)) => ctx.dll().color_space_in_use(object).then(|| unsupported(API, Gdi32Case::SelectedColorSpace)),
    };
    if let Some(end) = refusal {
        return Err(end);
    }
    // 消したフォントは、選んでいてもいなくても GetObjectType が OBJ_FONT のまま残る (guest/fontselect.golden の delete.*)。
    if ctx.dll().pen_in_use(object) || matches!(ctx.dll().get(object), Some(Object::Font(..))) {
        ctx.dll_mut().keep_deleted(object);
        return Ok(Reply::Return(TRUE));
    }
    if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = ctx.dll_mut().remove(object) {
        super::needs::release_dib_bits(ctx, dib.bits)?;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: その色の単色のブラシを作り、ハンドルを返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_solid_brush(ctx: &mut Ctx<'_, '_, Gdi>, (color,): (u32,)) -> Result<Reply, End> {
    solid_brush(ctx, "CreateSolidBrush", color)
}

/// # 契約
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 網かけのブラシを作りハンドルを返す。負の形は NULL、6 も作れる (guest/gdihatch.golden)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn create_hatch_brush(ctx: &mut Ctx<'_, '_, Gdi>, (style, color): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateHatchBrush";
    if style.cast_signed() < 0 {
        return Ok(Reply::Return(0));
    }
    let color = Rgb::from_colorref(color).ok_or(unsupported(API, Gdi32Case::PaletteColor))?;
    let handle = ctx.dll_mut().insert(Object::Brush(Brush::Hatch(color, style))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// ビットマップの模様の色 `index` (上から下の行順の行・列) を、詰めた DIB の画素から読む。
///
/// # 契約
/// - 前: 画素は `layout` の並びで `bits` の先頭から置いてある
/// - 拒む: 形式の読めない画素 (色表の外の番号) なら `None`
/// - 後: 見た目の行 `index / 8`・列 `index % 8` の画素の色
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Layout, &[Quad], usize) -> Option<Rgb>)]
fn pattern_color(bits: &[u8], layout: Layout, palette: &[Quad], index: usize) -> Option<Rgb> {
    let row = index / 8;
    let column = index % 8;
    let height = usize::try_from(layout.height()).ok()?;
    let memory_row = if layout.top_down() { row } else { height.checked_sub(1)?.checked_sub(row)? };
    let stride = usize::try_from(layout.stride()).ok()?;
    let byte_len = usize::from(layout.depth().bits()).checked_add(7)? / 8;
    let start = memory_row.checked_mul(stride)?.checked_add(column.checked_mul(byte_len)?)?;
    let bytes = bits.get(start..start.checked_add(byte_len)?)?;
    let mut raw: u32 = 0;
    for (shift, byte) in bytes.iter().enumerate() {
        let shift = u32::try_from(shift).ok()?.checked_mul(8)?;
        raw |= u32::from(*byte).checked_shl(shift)?;
    }
    from_raw(raw, layout.depth(), palette)
}

/// # 契約
/// - 拒む: DIB_PAL_COLORS、読めない BITMAPINFO・画素、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、32 以外のビット数、BI_RGB 以外の圧縮、8x8 より小さいビットマップ、色表の外の番号の画素なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: NULL なら 0。他はビットマップの左上の 8x8 (見た目の行順) を写した模様のブラシを作りハンドルを返す。ブラシは写しなので元のビットマップを消しても残る (guest/gdipat.golden)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しと画素を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn create_dib_pattern_brush_pt(ctx: &mut Ctx<'_, '_, Gdi>, (packed, usage): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateDIBPatternBrushPt";
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(API, Gdi32Case::DibPalColors));
    }
    if packed == 0 {
        return Ok(Reply::Return(0));
    }
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(packed), HEADER_LEN).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
    if header_word(&header, 0) != 40 {
        return Err(unsupported(API, Gdi32Case::OtherInfoHeader));
    }
    let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
    if u16::from_le_bytes([planes_low, planes_high]) != 1 {
        return Err(unsupported(API, Gdi32Case::PlanesNotOne));
    }
    let depth = Depth::from_bits(u16::from_le_bytes([bits_low, bits_high])).ok_or(unsupported(API, Gdi32Case::OtherBitCount))?;
    if header_word(&header, 16) != BI_RGB {
        return Err(unsupported(API, Gdi32Case::OtherCompression));
    }
    let width = header_word(&header, 4).cast_signed();
    let height = header_word(&header, 8).cast_signed();
    let layout = Layout::new(width, height, depth).ok_or(unsupported(API, Gdi32Case::DibBadSize))?;
    if layout.width() < 8 || layout.height() < 8 {
        return Err(unsupported(API, Gdi32Case::BitmapSmallerThan8x8));
    }
    let (colors, table_len) = match depth {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
            let used = header_word(&header, 32);
            let cap = 1u32 << depth.bits();
            let count = if used == 0 { cap } else { used };
            let table = packed.checked_add(40).ok_or(unsupported(API, Gdi32Case::UnreadableBitmapInfo))?;
            let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(table), host_len(count.saturating_mul(4))).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
            (bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect::<Vec<Quad>>(), count)
        }
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => (Vec::new(), 0),
    };
    let bits_addr = packed.checked_add(40).and_then(|addr| addr.checked_add(table_len.saturating_mul(4))).ok_or(unsupported(API, Gdi32Case::UnreadablePixels))?;
    let bits = abi::read_vec(ctx.core().process, ctx.env(), Va::new(bits_addr), host_len(layout.bytes())).or_unsupported(API, Gdi32Case::UnreadablePixels)?;
    const BLACK_PATTERN: [Rgb; 64] = [Rgb { red: 0, green: 0, blue: 0 }; 64];
    let mut pattern = BLACK_PATTERN;
    for (index, cell) in pattern.iter_mut().enumerate() {
        *cell = pattern_color(&bits, layout, &colors, index).ok_or(unsupported(API, Gdi32Case::PixelOutsideColorTable))?;
    }
    let handle = ctx.dll_mut().insert(Object::Brush(Brush::Dib(pattern))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// COLORREF の色の単色のブラシを作る。
///
/// # 契約
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: その色の単色のブラシを作り、ハンドルを返す @test(sake::guests dcstate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<Reply, End>)]
pub(super) fn solid_brush(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, color: u32) -> Result<Reply, End> {
    let color = Rgb::from_colorref(color).ok_or(unsupported(api, Gdi32Case::PaletteColor))?;
    let handle = ctx.dll_mut().insert(Object::Brush(Brush::Solid(color))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// `len` 個の色表の、`start` から `count` 個の範囲。
///
/// # 契約
/// - 拒む: 色表の外に掛かれば `None`
/// - 後: `start` と `start + count` @kani(gdi_color_entries)
///
/// 篩型で絞らない: 番号はどの値でも (外は断る)
#[flux_rs::spec(fn(usize, usize, usize) -> Option<(usize, usize)>)]
pub(super) fn entries_of(start: usize, count: usize, len: usize) -> Option<(usize, usize)> {
    start.checked_add(count).filter(|end| *end <= len).map(|end| (start, end))
}

/// DC が選んでいる 8 ビットの DIB の色表の範囲 `start..start + count`。
///
/// # 契約
/// - 拒む: DC でない、8 ビットの DIB を選んでいない、色表を超える範囲なら `End`
/// - 後: DC が選んでいる DIB のハンドルと、色表の範囲 `start..start + count`
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32, u32, u32) -> Result<(Hgdi, usize, usize), End>)]
fn table_range(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, start: u32, count: u32) -> Result<(Hgdi, usize, usize), End> {
    let current = dc_ref_of(ctx.dll(), api, dc)?;
    let dib = ctx.dll().dib_of(current).ok_or(unsupported(api, Gdi32Case::DibWithoutColorTable))?;
    if !matches!(dib.layout.depth(), Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8) {
        return Err(unsupported(api, Gdi32Case::DibWithoutColorTable));
    }
    let (first, end) = entries_of(host_len(start), host_len(count), dib.palette.len()).ok_or(unsupported(api, Gdi32Case::RangeBeyondColorTable))?;
    Ok((current.bitmap().ok_or(state("DIB を選んだ DC のビットマップ"))?, first, end))
}

/// # 契約
/// - 拒む: 範囲が `table_range` の拒むものか、色を読めなければ `End`
/// - 後: 色表の範囲を読んだ色で置き換え、`count` を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 色を読むために借りる。色表は変えない
/// - 順序: 全ての色を読み終えてから色表へ書く
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_dib_color_table(ctx: &mut Ctx<'_, '_, Gdi>, (dc, start, count, colors): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetDIBColorTable";
    let (bitmap, first, end) = table_range(ctx, API, dc, start, count)?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(colors), end.saturating_sub(first).saturating_mul(4)).or_unsupported(API, Gdi32Case::UnreadableColor)?;
    let palette = ctx.dll_mut().palette_mut(bitmap).ok_or(state("色表が無い"))?;
    for (slot, quad) in palette.get_mut(first..end).ok_or(state("色表の範囲"))?.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *slot = Quad::from_bytes(*quad);
    }
    Ok(Reply::Return(count))
}

/// # 契約
/// - 拒む: DC でない、ウィンドウか画面の DC、範囲が `table_range` の拒むものか、既定のビットマップの色表の外から始まる範囲、書けない出力先なら `End`
/// - 後: 色表の範囲を RGBQUAD の並びで書き、`count` を返す。`count` が 0 なら 0 を返し、最後のエラーは変えない。装置のビットマップと色表の無い DIB (16・24・32 ビット) は ERROR_INVALID_HANDLE で 0。
///   既定のビットマップは黒と白の 2 色まで (数もその残りまでに切る) @test(sake::guests compatbits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_dib_color_table(ctx: &mut Ctx<'_, '_, Gdi>, (dc, start, count, colors): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetDIBColorTable";
    let current = dc_ref_of(ctx.dll(), API, dc)?;
    let selected = current.bitmap().and_then(|bitmap| ctx.dll().bitmap(bitmap));
    let tableless = match selected {
        Some(Bitmap::Device(_)) => true,
        Some(Bitmap::Dib(dib)) => matches!(dib.layout.depth(), Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32),
        Some(Bitmap::Default) | None => false,
    };
    if count == 0 && selected.is_some() {
        return Ok(Reply::Return(0));
    }
    if tableless {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if matches!(selected, Some(Bitmap::Default)) {
        let rest = super::device::MONO_TABLE.get(host_len(start)..).filter(|rest| !rest.is_empty()).ok_or(unsupported(API, Gdi32Case::RangeBeyondColorTable))?;
        let written: Vec<u8> = rest.iter().take(host_len(count)).flat_map(|quad| quad.bytes()).collect();
        let colors_written = crate::guest::len32(written.len() / 4).ok_or(state("色表の長さ"))?;
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(colors), &written).or_unsupported(API, Gdi32Case::UnwritableOut)?;
        return Ok(Reply::Return(colors_written));
    }
    let (bitmap, first, end) = table_range(ctx, API, dc, start, count)?;
    let palette = match ctx.dll().bitmap(bitmap) {
        Some(Bitmap::Dib(dib)) => dib.palette.get(first..end).ok_or(state("色表の範囲"))?.to_vec(),
        Some(Bitmap::Default | Bitmap::Device(_)) | None => return Err(state("色表が無い")),
    };
    let bytes: Vec<u8> = palette.iter().flat_map(|quad| quad.bytes()).collect();
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(colors), &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(count))
}
