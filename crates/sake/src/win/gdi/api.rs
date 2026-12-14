//! gdi32 の関数の表と、オブジェクトの関数 (DC、DIB セクション、ブラシ、選択、削除、色表)。
//! 描画の関数は [`super::draw`]。

use kome::Resource;

use super::blend::{gdi_alpha_blend, gdi_transparent_blt};
use super::draw::{bit_blt, mask_blt, plg_blt, gradient_fill, stretch_blt, stretch_di_bits, set_di_bits_to_device, line_to, rectangle, ellipse, round_rect, arc, arc_to, chord, pie, angle_arc, polygon, polyline, poly_bezier, poly_bezier_to, poly_polygon, polyline_to, gdi_flush, get_pixel, get_clip_box, get_clip_rgn, ext_select_clip_rgn, fill_rgn, pt_visible, rect_visible, offset_clip_rgn, exclude_clip_rect, paint_rgn, invert_rgn, frame_rgn, intersect_clip_rect, pat_blt, select_clip_rgn, set_pixel, set_viewport_org_ex, set_window_org_ex};
use super::path::{abort_path, begin_path, close_figure, end_path, fill_path, flatten_path, get_miter_limit, get_path, path_to_region, select_clip_path, set_miter_limit, stroke_and_fill_path, stroke_path, widen_path};
use super::surface::{Depth, Layout, Quad, Rgb, from_raw};
use super::xform::{combine_transform, dp_to_lp, get_graphics_mode, get_map_mode, get_viewport_ext_ex, get_viewport_org_ex, get_window_ext_ex, get_window_org_ex, get_world_transform, lp_to_dp, modify_world_transform, offset_viewport_org_ex, offset_window_org_ex, scale_viewport_ext_ex, scale_window_ext_ex, set_graphics_mode, set_map_mode, set_viewport_ext_ex, set_window_ext_ex, set_world_transform};
use super::{Bitmap, Brush, DcState, Dib, Format, Hgdi, Life, Object, Surface};
use crate::end::End;
use crate::win::error::WinError;
use crate::guest::{PAGE, Va, align_up, host_len};
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::{Env, Reply, Windows, state};

/// 実装している gdi32 の関数。
pub static APIS: [Api; 87] = [
    api!("gdi32", "BeginPath", begin_path, 1),
    api!("gdi32", "EndPath", end_path, 1),
    api!("gdi32", "AbortPath", abort_path, 1),
    api!("gdi32", "CloseFigure", close_figure, 1),
    api!("gdi32", "GetPath", get_path, 4),
    api!("gdi32", "FlattenPath", flatten_path, 1),
    api!("gdi32", "WidenPath", widen_path, 1),
    api!("gdi32", "StrokePath", stroke_path, 1),
    api!("gdi32", "FillPath", fill_path, 1),
    api!("gdi32", "StrokeAndFillPath", stroke_and_fill_path, 1),
    api!("gdi32", "SelectClipPath", select_clip_path, 2),
    api!("gdi32", "PathToRegion", path_to_region, 1),
    api!("gdi32", "SetMiterLimit", set_miter_limit, 3),
    api!("gdi32", "GetMiterLimit", get_miter_limit, 2),
    api!("gdi32", "CreateCompatibleDC", create_compatible_dc, 1),
    api!("gdi32", "DeleteDC", delete_dc, 1),
    api!("gdi32", "CreateDIBSection", create_dib_section, 6),
    api!("gdi32", "SelectObject", select_object, 2),
    api!("gdi32", "DeleteObject", delete_object, 1),
    api!("gdi32", "CreateSolidBrush", create_solid_brush, 1),
    api!("gdi32", "CreateHatchBrush", create_hatch_brush, 2),
    api!("gdi32", "CreateDIBPatternBrushPt", create_dib_pattern_brush_pt, 2),
    api!("gdi32", "PatBlt", pat_blt, 6),
    api!("gdi32", "BitBlt", bit_blt, 9),
    api!("gdi32", "MaskBlt", mask_blt, 12),
    api!("gdi32", "PlgBlt", plg_blt, 10),
    api!("gdi32", "GdiGradientFill", gradient_fill, 6),
    api!("gdi32", "StretchBlt", stretch_blt, 11),
    api!("gdi32", "StretchDIBits", stretch_di_bits, 13),
    api!("gdi32", "SetDIBitsToDevice", set_di_bits_to_device, 12),
    api!("gdi32", "LineTo", line_to, 3),
    api!("gdi32", "Rectangle", rectangle, 5),
    api!("gdi32", "Ellipse", ellipse, 5),
    api!("gdi32", "AngleArc", angle_arc, 6),
    api!("gdi32", "Arc", arc, 9),
    api!("gdi32", "ArcTo", arc_to, 9),
    api!("gdi32", "Chord", chord, 9),
    api!("gdi32", "Pie", pie, 9),
    api!("gdi32", "RoundRect", round_rect, 7),
    api!("gdi32", "Polygon", polygon, 3),
    api!("gdi32", "Polyline", polyline, 3),
    api!("gdi32", "PolyBezier", poly_bezier, 3),
    api!("gdi32", "PolyBezierTo", poly_bezier_to, 3),
    api!("gdi32", "PolyPolygon", poly_polygon, 4),
    api!("gdi32", "PolylineTo", polyline_to, 3),
    api!("gdi32", "GdiAlphaBlend", gdi_alpha_blend, 11),
    api!("gdi32", "GdiTransparentBlt", gdi_transparent_blt, 11),
    api!("gdi32", "SetPixel", set_pixel, 4),
    api!("gdi32", "GetPixel", get_pixel, 3),
    api!("gdi32", "GetClipBox", get_clip_box, 2),
    api!("gdi32", "SetViewportOrgEx", set_viewport_org_ex, 4),
    api!("gdi32", "SetWindowOrgEx", set_window_org_ex, 4),
    api!("gdi32", "SetMapMode", set_map_mode, 2),
    api!("gdi32", "GetMapMode", get_map_mode, 1),
    api!("gdi32", "SetGraphicsMode", set_graphics_mode, 2),
    api!("gdi32", "GetGraphicsMode", get_graphics_mode, 1),
    api!("gdi32", "SetWindowExtEx", set_window_ext_ex, 4),
    api!("gdi32", "SetViewportExtEx", set_viewport_ext_ex, 4),
    api!("gdi32", "GetWindowExtEx", get_window_ext_ex, 2),
    api!("gdi32", "GetViewportExtEx", get_viewport_ext_ex, 2),
    api!("gdi32", "GetWindowOrgEx", get_window_org_ex, 2),
    api!("gdi32", "GetViewportOrgEx", get_viewport_org_ex, 2),
    api!("gdi32", "OffsetWindowOrgEx", offset_window_org_ex, 4),
    api!("gdi32", "OffsetViewportOrgEx", offset_viewport_org_ex, 4),
    api!("gdi32", "ScaleWindowExtEx", scale_window_ext_ex, 6),
    api!("gdi32", "ScaleViewportExtEx", scale_viewport_ext_ex, 6),
    api!("gdi32", "LPtoDP", lp_to_dp, 3),
    api!("gdi32", "DPtoLP", dp_to_lp, 3),
    api!("gdi32", "SetWorldTransform", set_world_transform, 2),
    api!("gdi32", "GetWorldTransform", get_world_transform, 2),
    api!("gdi32", "ModifyWorldTransform", modify_world_transform, 3),
    api!("gdi32", "CombineTransform", combine_transform, 3),
    api!("gdi32", "IntersectClipRect", intersect_clip_rect, 5),
    api!("gdi32", "PtVisible", pt_visible, 3),
    api!("gdi32", "RectVisible", rect_visible, 2),
    api!("gdi32", "OffsetClipRgn", offset_clip_rgn, 3),
    api!("gdi32", "ExcludeClipRect", exclude_clip_rect, 5),
    api!("gdi32", "SelectClipRgn", select_clip_rgn, 2),
    api!("gdi32", "ExtSelectClipRgn", ext_select_clip_rgn, 3),
    api!("gdi32", "GetClipRgn", get_clip_rgn, 2),
    api!("gdi32", "FillRgn", fill_rgn, 3),
    api!("gdi32", "PaintRgn", paint_rgn, 2),
    api!("gdi32", "InvertRgn", invert_rgn, 2),
    api!("gdi32", "FrameRgn", frame_rgn, 5),
    api!("gdi32", "GdiFlush", gdi_flush, 0),
    api!("gdi32", "SetDIBColorTable", set_dib_color_table, 4),
    api!("gdi32", "GetDIBColorTable", get_dib_color_table, 4),
];

/// BITMAPINFOHEADER の大きさ。
pub(super) const HEADER_LEN: usize = 40;
/// DIB_RGB_COLORS。
pub(super) const DIB_RGB_COLORS: u32 = 0;
/// BI_RGB。
pub(super) const BI_RGB: u32 = 0;

/// BI_BITFIELDS (16 ビットの画素のマスクが見出しに続く)。
pub(super) const BI_BITFIELDS: u32 = 3;

/// ゲストのメモリを読む。読めなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば `addr` からの `len` バイト、読めなければ `None`
/// - 変える: env
/// - 失敗: 変えうる env — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
pub(super) fn read_guest(win: &Windows, env: &mut Env<'_>, addr: u32, len: usize) -> Result<Option<Vec<u8>>, End> {
    let mut bytes = vec![0u8; len];
    Ok(env.mem(win.process, |mem| mem.read(Va::new(addr), &mut bytes))?.ok().map(|()| bytes))
}

/// ゲストのメモリへ書く。書けなければ `false`。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 全て書ければ `true`、書けなければ `false`
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn write_guest(win: &Windows, env: &mut Env<'_>, addr: u32, bytes: &[u8]) -> Result<bool, End> {
    Ok(env.mem(win.process, |mem| mem.write(Va::new(addr), bytes))?.is_ok())
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドルなら `End`
/// - 後: そのハンドルの DC の現在の状態
/// - 失敗: 何も変えない
pub(super) fn dc_ref_of<'a>(win: &'a Windows, api: &'static str, handle: u32) -> Result<&'a DcState, End> {
    win.gdi.dc_ref(Hgdi(handle)).ok_or(unsupported(api, "DC でないハンドル"))
}

/// # 契約
/// - 前: なし
/// - 拒む: メモリ DC と互換の DC か DC でないハンドルなら `End`。DC を作れなければ `Limit(Objects)`
/// - 後: NULL (画面)、画面かウィンドウの DC と互換の、既定のビットマップと白いブラシを選んだ DC を作り、そのハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_compatible_dc(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    // 画面とウィンドウの DC は同じ 32 ビットの形式なので、NULL (画面) と同じ DC を作る。
    // 実機は DC でないハンドルをエラーを変えずに 0 (失敗) とする (membad プローブの createcompat.brush)。
    if dc != 0 && win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return Ok(Reply::Return(0));
    }
    if dc != 0 && dc_ref_of(win, "CreateCompatibleDC", dc)?.bitmap().is_some() {
        return Err(unsupported("CreateCompatibleDC", "メモリ DC と互換の DC"));
    }
    let state = win.gdi.new_dc(Surface::Bitmap(win.gdi.default_bitmap()), None);
    let handle = win.gdi.insert(Object::Dc(state)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないか、ウィンドウの DC (ReleaseDC・EndPaint で返す) なら `End`
/// - 後: 選んでいたビットマップを放し、DC を消して TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn delete_dc(win: &mut Windows, env: &mut Env<'_>, at: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で FALSE とする (membad プローブの deletedc.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, FALSE);
    }
    dc_ref_of(win, "DeleteDC", dc)?.bitmap().ok_or(unsupported("DeleteDC", "ウィンドウの DC (ReleaseDC・EndPaint で返す)"))?;
    win.gdi.retire_dc(Hgdi(dc));
    Ok(Reply::Return(TRUE))
}

/// 見出しの 32 ビットの語。
///
/// # 契約
/// - 前: なし
/// - 後: `at` からの 4 バイトの小さい端の語。見出しを超えれば 0
pub(super) fn header_word(header: &[u8], at: usize) -> u32 {
    header.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, u32::from_le_bytes)
}

/// # 契約
/// - 前: なし
/// - 拒む: DIB_PAL_COLORS、ファイルの写像、読めない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、BI_RGB でも 16 ビットの BI_BITFIELDS でもない圧縮、5-6-5 でないマスク、形の作れない大きさ、ビット数の色表を超える色の数、書けない ppvBits なら `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: ページの境へ揃えた読み書きできるゲストのメモリを確保し、ppvBits へその場所を書いて、DIB のビットマップを作りハンドルを返す
/// - 変える: env, win.gdi, win.allocations
/// - 失敗: 変えうる env, win.allocations — 見出しを読むために借りる。確保した後で ppvBits を書けなければ確保を戻してから止まる。オブジェクトが尽きれば確保したメモリが残る
/// - 順序: メモリを確保してから ppvBits を書き、その後でビットマップを作る
fn create_dib_section(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, info, usage, bits_out, section, _offset]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "CreateDIBSection";
    if section != 0 {
        return Err(unsupported(API, "ファイルの写像の指定"));
    }
    let header = match crate::win::api::read_vec(win, env, at, info, HEADER_LEN)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
    // 実機: 見出しの大きさは 12 (BITMAPCOREHEADER) か 40 以上なら読む (membad プローブの
    // setdib.size* — 41・44・100・110 も成功し、13-39 は無音の失敗)。失敗は last error を変えない。
    let core = header_word(&header, 0) == 12;
    if !core && !(40..=248).contains(&header_word(&header, 0)) {
        return Ok(Reply::Return(0));
    }
    // 実機: BITMAPCOREHEADER (12) も読む (membad プローブの cdibsect.core) — 幅と高さは 16 ビットで圧縮は無い。
    let (planes, bits, compression) = if core {
        (header_word(&header, 8) & 0xffff, (header_word(&header, 10) & 0xffff) as u16, BI_RGB)
    } else {
        let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
        (u32::from(u16::from_le_bytes([planes_low, planes_high])), u16::from_le_bytes([bits_low, bits_high]), header_word(&header, 16))
    };
    if planes != 1 {
        return Err(unsupported(API, "planes が 1 でない"));
    }
    let depth = if compression == BI_RGB {
        // 1・4・8・16・24・32 以外のビット数は失敗を返す (kikizake edge-dib-2bpp)。
        match Depth::from_bits(bits) {
            Some(depth) => depth,
            None => return Ok(Reply::Return(0)),
        }
    } else if compression == BI_BITFIELDS && bits == 16 {
        // 5-6-5 のマスク (0xF800・0x07E0・0x001F) だけを扱う。マスクは見出しに続く 3 DWORD。
        let masks_addr = info.checked_add(40).ok_or(state("マスクの位置"))?;
        let masks = match crate::win::api::read_vec(win, env, at, masks_addr, 12)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
        // 実機: どんなマスクでも受理する (bfsec — 5-5-5 も野性のマスクでも成功)。全部ゼロなら 0x57 で 0。
        // 5-5-5 は正確に、他は 5-6-5 と同じ並びで覚える (並びは同じ 16 ビット、色の読みだけ近似)。
        if masks.iter().all(|&byte| byte == 0) {
            win.set_last_error(env, at.thread, WinError(0x57))?;
            return Ok(Reply::Return(0));
        }
        if masks == [0x00, 0x7C, 0x00, 0x00, 0xE0, 0x03, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00] { Depth::Rgb555 } else { Depth::Rgb565 }
    } else {
        return Err(unsupported(API, "BI_RGB でも 16 ビットの BI_BITFIELDS でもない圧縮"));
    };
    let (width, height) = if core {
        ((header_word(&header, 4) & 0xffff).cast_signed(), (header_word(&header, 6) & 0xffff).cast_signed())
    } else {
        (header_word(&header, 4).cast_signed(), header_word(&header, 8).cast_signed())
    };
    let layout = Layout::new(width, height, depth).ok_or(unsupported(API, "幅が正でないか高さが 0 か大きすぎる DIB"))?;
    let palette = match depth {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
            let used = header_word(&header, 32);
            let cap = 1u32 << depth.bits();
            let count = if used == 0 { cap } else { used };
            let table = info.wrapping_add(header_word(&header, 0));
            if usage != DIB_RGB_COLORS {
                // 実機: 番号の形式では色表は u16 の番号の並びで、それぞれ DC に選んであるパレットの
                // 番号を大きさで割った剰余の項目の色になる (membad プローブの dibpal — 大きさ 3 で
                // 番号 4 は項目 1・0xffff は項目 0)。翻訳は論理パレットの色をそのまま読む。
                let bytes = match crate::win::api::read_vec(win, env, at, table, host_len(count.saturating_mul(2)))? {
                    Ok(bytes) => bytes,
                    Err(reply) => return Ok(reply),
                };
                // 実機: DC が無い (NULL など) なら 0 と ERROR_INVALID_PARAMETER (membad プローブの dibpalnul — 0x57)。
                match super::palette::translate_indices(win, dc, &bytes) {
                    Some(colors) => colors,
                    None => return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0),
                }
            } else {
                let bytes = match crate::win::api::read_vec(win, env, at, table, host_len(count.saturating_mul(4)))? {
                    Ok(bytes) => bytes,
                    Err(reply) => return Ok(reply),
                };
                bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
            }
        }
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => Vec::new(),
    };
    let bits = dib_bits(win, env, layout)?;
    if bits_out != 0 && !write_guest(win, env, bits_out, &bits.get().to_le_bytes())? {
        win.release(env, bits)?;
        return Err(unsupported(API, "書けない ppvBits"));
    }
    Ok(Reply::Return(insert_dib(win, Dib { bits, mapped: dib_mapped(layout)?, layout, palette })?.0))
}

/// DIB の画素のメモリの長さ (ページの倍数)。
///
/// # 契約
/// - 前: なし
/// - 拒む: ページへ揃えるとあふれれば `Limit(BackingBytes)`
/// - 後: 並びのバイト数をページの境へ切り上げた長さ
fn dib_mapped(layout: Layout) -> Result<u32, End> {
    align_up(layout.bytes(), PAGE).ok_or(End::Limit(Resource::BackingBytes))
}

/// DIB の画素のメモリを確保する (中身は 0)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 長さがあふれるか場所が尽きれば `Limit`
/// - 後: ページの境へ揃えた読み書きできるゲストのメモリの場所
/// - 変える: env, win.allocations
/// - 失敗: 変えうる env — 確保の途中で止まる
fn dib_bits(win: &mut Windows, env: &mut Env<'_>, layout: Layout) -> Result<Va, End> {
    win.allocate(env, dib_mapped(layout)?, crate::win::vm::Origin::DibBits)?.map_err(End::Limit)
}

/// DIB のビットマップを覚えてハンドルを返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: どの DC にも選んでいない DIB のビットマップのハンドル
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn insert_dib(win: &mut Windows, dib: Dib) -> Result<Hgdi, End> {
    win.gdi.insert(Object::Bitmap(Bitmap::Dib(dib), None)).ok_or(End::Limit(Resource::Objects))
}

/// 下から上の 24 ビットの DIB のビットマップを作り、上から下の行の B G R の画素 `bgr` を書く
/// (OleLoadPicture の絵。CreateDIBSection と同じ DIB で、行の終わりは 4 バイトへ揃える)。
///
/// # 契約
/// - 前: `bgr` は `width * height * 3` バイト @caller
/// - 拒む: 幅か高さが 0 か大きすぎる、画素の数が合わない、書けなければ `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: 画素を下の行から書いた DIB のビットマップのハンドル @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win.gdi, win.allocations
/// - 失敗: 変えうる env, win.allocations — 確保した後で書けなければ確保を戻してから止まる
pub(crate) fn picture_dib(win: &mut Windows, env: &mut Env<'_>, api: &'static str, width: u32, height: u32, bgr: &[u8]) -> Result<Hgdi, End> {
    let wide = i32::try_from(width).map_err(|_| unsupported(api, "大きすぎる絵"))?;
    let high = i32::try_from(height).map_err(|_| unsupported(api, "大きすぎる絵"))?;
    let layout = Layout::new(wide, high, Depth::Rgb24).ok_or(unsupported(api, "幅か高さが 0 か大きすぎる絵"))?;
    let row = host_len(width.checked_mul(3).ok_or(unsupported(api, "大きすぎる絵"))?);
    let stride = host_len(layout.stride());
    let mut bytes = vec![0u8; host_len(layout.bytes())];
    let rows = bgr.chunks_exact(row.max(1));
    if rows.len() != host_len(height) || !rows.remainder().is_empty() {
        return Err(state("絵の画素の数"));
    }
    for (line, target) in rows.rev().zip(bytes.chunks_exact_mut(stride.max(1))) {
        target.get_mut(..row).ok_or(state("DIB の行"))?.copy_from_slice(line);
    }
    let bits = dib_bits(win, env, layout)?;
    if !write_guest(win, env, bits.get(), &bytes)? {
        win.release(env, bits)?;
        return Err(state("DIB の画素を書けない"));
    }
    insert_dib(win, Dib { bits, mapped: dib_mapped(layout)?, layout, palette: Vec::new() })
}

/// DC に選んでいない DIB のビットマップを消し、画素のメモリを解放する (IPicture の Release)。
///
/// # 契約
/// - 前: なし
/// - 拒む: DIB のビットマップでない、または DC に選んであれば `End`
/// - 後: ビットマップを外し、画素のメモリを解放する @test(sake::olepicture olepicture::the_default_host_matches_windows)
/// - 変える: env, win.gdi, win.allocations
/// - 失敗: 変えうる env, win.allocations — 外した後で解放の途中で止まる
pub(crate) fn delete_dib(win: &mut Windows, env: &mut Env<'_>, api: &'static str, bitmap: Hgdi) -> Result<(), End> {
    let Some(Object::Bitmap(Bitmap::Dib(_), owner)) = win.gdi.get(bitmap) else {
        return Err(unsupported(api, "消えた絵のビットマップ"));
    };
    if owner.is_some() {
        return Err(unsupported(api, "DC に選んである絵のビットマップ"));
    }
    if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = win.gdi.remove(bitmap) {
        win.release(env, dib.bits)?;
    }
    Ok(())
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない (フォントを NULL の DC に選ぶ他)、選べないハンドル (作ったパレット・色空間を含む)、選んだまま消したペン、別の DC に選んであるビットマップ、ウィンドウの DC へのビットマップなら `End`
/// - 後: ビットマップなら前のビットマップを放して新しいものを DC に選び、ブラシ・ペン・フォントなら DC のブラシ・ペン・フォントを替え、前に選んでいたもののハンドルを返す (ペンは初め BLACK_PEN、フォントは初め SYSTEM_FONT。最後のエラーは変えない)。消したフォントは選ばずに NULL、フォントを NULL の DC に選べば ERROR_INVALID_HANDLE で NULL、DeleteDC で消した DC なら ERROR_INVALID_PARAMETER で NULL、標準のパレットは ERROR_INVALID_FUNCTION で NULL @test(the_gdi_scenario_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(sake::fontselect fontselect::the_default_host_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env, win.gdi — 最後のエラーを書く途中で止まる
/// - 順序: 新しいビットマップを予約してから保存中でない前のものを放す
fn select_object(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, object]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "SelectObject";
    // NULL の DC にフォントを選ぶと ERROR_INVALID_HANDLE で NULL (guest/fontselect.golden の null.dc)。
    if dc == 0 && matches!(win.gdi.get(Hgdi(object)), Some(Object::Font(..))) {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    // DeleteDC で消した DC は ERROR_INVALID_PARAMETER で NULL (guest/fontselect.golden の dead.dc)。
    if win.gdi.is_dead_dc(Hgdi(dc)) {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    // 実機は GDI の表に無いハンドルを ERROR_INVALID_HANDLE で NULL とする (membad プローブの select.garbage_dc)。
    // 型の違う有効な GDI オブジェクト (brush を dc に) はエラーを変えずに NULL (selobj.brushdc)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        if win.gdi.get(Hgdi(dc)).is_some() {
            return Ok(Reply::Return(0));
        }
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    let (object, dc) = (Hgdi(object), Hgdi(dc));
    // 標準のパレットは選べず、ERROR_INVALID_FUNCTION で NULL (guest/fontselect.golden の memory.stock15)。
    if win.gdi.is_stock(object) && matches!(win.gdi.get(object), Some(Object::Palette(_))) {
        return win.fail(env, at.thread, WinError::INVALID_FUNCTION, 0);
    }
    let field: fn(&mut DcState) -> &mut Hgdi = match win.gdi.get(object) {
        Some(Object::Bitmap(bitmap, owner)) => {
            // 選択を外されたゾンビは選べず NULL (membad プローブの delselbmp.reselect2 は 0)。
            if owner.is_none() && win.gdi.is_dead_bitmap(object) {
                return Ok(Reply::Return(0));
            }
            if owner.is_some_and(|owner| owner != dc) {
                if matches!(bitmap, Bitmap::Dib(_)) {
                    return Err(unsupported(API, "別の DC に選んであるビットマップ"));
                }
                return Ok(Reply::Return(0));
            }
            let old = win.gdi.select_bitmap(dc, object).ok_or(unsupported(API, "ウィンドウの DC へのビットマップ"))?;
            return Ok(Reply::Return(old.0));
        }
        Some(Object::Brush(_, Life::Live)) => |state| &mut state.brush,
        // 消したブラシは選べず NULL (membad プローブの delsel.reselect は 0)。
        Some(Object::Brush(_, Life::Deleted)) => return Ok(Reply::Return(0)),
        Some(Object::Pen(_, Life::Live)) => |state| &mut state.pen,
        Some(Object::Pen(_, Life::Deleted)) => return Err(unsupported(API, "選んだまま消したペン")),
        Some(Object::Font(_, Life::Live)) => |state| &mut state.font,
        // 消したフォントは選べず、NULL を返して最後のエラーを変えない (guest/fontselect.golden の deleted.select)。
        Some(Object::Font(_, Life::Deleted)) => return Ok(Reply::Return(0)),
        Some(Object::Palette(_)) => return Err(unsupported(API, "パレット (SelectPalette で選ぶ)")),
        // 実機は選べないオブジェクト (DC など) をエラーを変えずに NULL で返す (membad プローブの select.dc_into_dc)。
        Some(Object::Dc(_) | Object::Region(_)) | None => return Ok(Reply::Return(0)),
        Some(Object::ColorSpace) => return Err(unsupported(API, "選べないハンドル")),
    };
    let current = win.gdi.dc_state_mut(dc).ok_or(state("選んだ DC が無い"))?;
    let old = std::mem::replace(field(current), object);
    Ok(Reply::Return(old.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC のハンドル、DC に選んであるビットマップかブラシかパレット、標準でない色空間なら `End`
/// - 後: 標準のオブジェクトなら消さずに TRUE、作ったフォントは消したもの (GetObjectType は OBJ_FONT のまま、選べない) にして TRUE、無いハンドル、選んだまま消したペン、消したフォントなら FALSE (最後のエラーは変えない)。DC に選んであるペンは選んだまま消したものにして TRUE。他は消して、DIB ならそのメモリを解放して TRUE @test(the_gdi_scenario_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(the_fonts_scenario_translated_matches_windows) @test(sake::fontselect fontselect::the_default_host_matches_windows)
/// - 変える: env, win.gdi, win.allocations
/// - 失敗: 変えうる env, win.gdi, win.allocations — オブジェクトを消した後でメモリの解放が止まる
/// - 順序: オブジェクトを消してからメモリを解放する
fn delete_object(win: &mut Windows, env: &mut Env<'_>, _: At, [object]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "DeleteObject";
    let object = Hgdi(object);
    if win.gdi.is_stock(object) {
        // 標準のオブジェクトは消えず、TRUE を返す (Windows 実機)。
        return Ok(Reply::Return(TRUE));
    }
    // 借りたオブジェクトの型紙の枝から抜けると Flux が止まるので、止める理由を決めてから抜ける。
    let refusal = match win.gdi.get(object) {
        None | Some(Object::Pen(_, Life::Deleted) | Object::Font(_, Life::Deleted) | Object::Brush(_, Life::Deleted)) => return Ok(Reply::Return(FALSE)),
        Some(Object::Dc(_)) => Some(unsupported(API, "DC のハンドル")),
        // 実機 (membad プローブの delsel.bitmap): 選んであるビットマップの削除は TRUE で、消しても
        // GetObjectType は 7 のまま残り、その DC に選び直せる (delselbmp.reselect)。ただし選択を外すと
        // 選び直せなくなり (reselect2 は 0)、もう一度の削除も FALSE になる (del3)。選ばれていない
        // ビットマップは普通に消える。
        Some(Object::Bitmap(..)) if win.gdi.is_dead_bitmap(object) && matches!(win.gdi.get(object), Some(Object::Bitmap(_, None))) => return Ok(Reply::Return(FALSE)),
        Some(Object::Bitmap(..)) => None,
        Some(Object::Brush(_, Life::Live)) => None,
        // 実機 (membad プローブの delsel.palette): 選んであるパレットの削除は FALSE で失敗する — 消えない。
        Some(Object::Palette(_)) if win.gdi.palette_in_use(object) => return Ok(Reply::Return(FALSE)),
        Some(Object::Palette(_)) => None,
        Some(Object::Pen(_, Life::Live) | Object::Font(_, Life::Live) | Object::Region(_)) => None,
        Some(Object::ColorSpace) => Some(unsupported(API, "標準でない色空間")),
    };
    if let Some(end) = refusal {
        return Err(end);
    }
    // 消したフォントは、選んでいてもいなくても GetObjectType が OBJ_FONT のまま残る (guest/fontselect.golden の delete.*)。
    // 実機 (membad プローブの delsel.brush): 選んだまま消したブラシは TRUE で、DC では使えたまま、
    // ハンドルは選び直せない (delsel.reselect は 0)。ペンと同じく消したものとして残す。
    if matches!(win.gdi.get(object), Some(Object::Bitmap(_, Some(_)))) {
        win.gdi.retire_bitmap(object);
        return Ok(Reply::Return(TRUE));
    }
    if win.gdi.pen_in_use(object) || win.gdi.brush_in_use(object) || matches!(win.gdi.get(object), Some(Object::Font(..))) {
        win.gdi.keep_deleted(object);
        return Ok(Reply::Return(TRUE));
    }
    if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = win.gdi.remove(object) {
        win.release(env, dib.bits)?;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: その色の単色のブラシを作り、ハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_solid_brush(win: &mut Windows, _: &mut Env<'_>, _: At, [color]: [u32; 1]) -> Result<Reply, End> {
    solid_brush(win, "CreateSolidBrush", color)
}

/// # 契約
/// - 前: なし
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 網かけのブラシを作りハンドルを返す。負の形は NULL、6 も作れる (guest/gdihatch.golden)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_hatch_brush(win: &mut Windows, _: &mut Env<'_>, _: At, [style, color]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "CreateHatchBrush";
    if style.cast_signed() < 0 {
        return Ok(Reply::Return(0));
    }
    let handle = win.gdi.insert(Object::Brush(Brush::Hatch(color, style), Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// 32 ビットのビットマップの画素 `index` (上から下の行順) の 4 バイト目 (alpha の位置) を読む。
///
/// # 契約
/// - 前: 画素は `layout` の並びで `bits` の先頭から置いてある
/// - 後: 見た目の行・列の画素の 4 バイト目。読めない位置なら 0
fn pattern_alpha(bits: &[u8], layout: Layout, index: usize) -> u8 {
    let width = usize::try_from(layout.width()).unwrap_or(1);
    let row = index / width;
    let column = index % width;
    let height = usize::try_from(layout.height()).unwrap_or(0);
    let memory_row = if layout.top_down() { row } else { height.saturating_sub(1).saturating_sub(row) };
    let stride = usize::try_from(layout.stride()).unwrap_or(0);
    let at = memory_row.wrapping_mul(stride).wrapping_add(column.wrapping_mul(4)).wrapping_add(3);
    bits.get(at).copied().unwrap_or(0)
}

/// ビットマップの模様の色 `index` (上から下の行順) を、詰めた DIB の画素から読む。
///
/// # 契約
/// - 前: 画素は `layout` の並びで `bits` の先頭から置いてある
/// - 拒む: 並びの読めない画素なら `None`
/// - 後: 見た目の行・列の画素の色
fn pattern_color(bits: &[u8], layout: Layout, palette: &[Quad], index: usize) -> Option<Rgb> {
    let width = usize::try_from(layout.width()).ok()?;
    let row = index / width;
    let column = u32::try_from(index % width).ok()?;
    let height = usize::try_from(layout.height()).ok()?;
    let memory_row = if layout.top_down() { row } else { height.checked_sub(1)?.checked_sub(row)? };
    let stride = usize::try_from(layout.stride()).ok()?;
    let start = memory_row.checked_mul(stride)?;
    let bytes = bits.get(start..start.checked_add(stride)?)?;
    let raw = super::dibcopy::row_pixel(bytes, column, layout.depth())?;
    Some(from_raw(raw, layout.depth(), palette))
}

/// # 契約
/// - 前: なし
/// - 拒む: DIB_PAL_COLORS、読めない BITMAPINFO・画素、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、BI_RGB 以外の圧縮、幅が正でないか高さが 0 か大きすぎる DIB、大きすぎるビットマップなら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: NULL なら 0。他はビットマップ全体 (見た目の行順) を写した模様のブラシを作りハンドルを返す。模様はビットマップ自身の幅と高さで並ぶ (kikizake gdi — 8x8 より小さくても大きくてもその大きさ)。ブラシは写しなので元のビットマップを消しても残る (guest/gdipat.golden)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 見出しと画素を読むために借りる
fn create_dib_pattern_brush_pt(win: &mut Windows, env: &mut Env<'_>, at: At, [packed, usage]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "CreateDIBPatternBrushPt";
    if packed == 0 {
        return Ok(Reply::Return(0));
    }
    let header = match crate::win::api::read_vec(win, env, at, packed, HEADER_LEN)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
    // 実機: 見出しの大きさは 40 以上なら読む (membad プローブの setdib.size* — 41・44・100・110 も成功し、
    // 13-39 は無音の失敗)。core の見出し (12) は読み出しの経路で扱う。失敗は last error を変えない。
    if header_word(&header, 0) != 12 && !(40..=248).contains(&header_word(&header, 0)) {
        return Ok(Reply::Return(0));
    }
    // 実機: BITMAPCOREHEADER (12) も読む (membad プローブの cdibbrush.core) —
    // 幅と高さは 16 ビットで圧縮は無く、色表の項目は 3 バイト。
    let core = header_word(&header, 0) == 12;
    let (planes, bits, compression, width, height) = if core {
        (header_word(&header, 8) & 0xffff, (header_word(&header, 10) & 0xffff) as u16, BI_RGB, header_word(&header, 4) & 0xffff, header_word(&header, 6) & 0xffff)
    } else {
        let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
        (u32::from(u16::from_le_bytes([planes_low, planes_high])), u16::from_le_bytes([bits_low, bits_high]), header_word(&header, 16), header_word(&header, 4), header_word(&header, 8))
    };
    if planes != 1 {
        return Err(unsupported(API, "planes が 1 でない"));
    }
    // 実機: 1・4・8・16・24・32 以外のビット数は無音で 0 (membad プローブの brushbit.bit2/bit3/bit5 — last error は変わらない)。
    let Some(depth) = Depth::from_bits(bits) else { return Ok(Reply::Return(0)) };
    // 実機: DIB_PAL_COLORS は色表の無い形式では色表に関わらない。番号の形式での翻訳は測っていない。
    if usage != DIB_RGB_COLORS && matches!(depth, Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8) {
        return Err(unsupported(API, "番号の形式での DIB_PAL_COLORS"));
    }
    if compression != BI_RGB {
        return Err(unsupported(API, "BI_RGB 以外の圧縮"));
    }
    let width = width.cast_signed();
    let height = height.cast_signed();
    let layout = Layout::new(width, height, depth).ok_or(unsupported(API, "幅が正でないか高さが 0 か大きすぎる DIB"))?;
    let entry = if core { 3 } else { 4 };
    let (colors, table_len) = match depth {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
            let used = if core { 0 } else { header_word(&header, 32) };
            let cap = 1u32 << depth.bits();
            let count = if used == 0 { cap } else { used };
            let table = packed.wrapping_add(header_word(&header, 0));
            let bytes = match crate::win::api::read_vec(win, env, at, table, host_len(count.saturating_mul(entry)))? {
                Ok(bytes) => bytes,
                Err(reply) => return Ok(reply),
            };
            let colors = if core {
                bytes.as_chunks::<3>().0.iter().map(|triple| Quad::from_bytes([triple[0], triple[1], triple[2], 0])).collect::<Vec<Quad>>()
            } else {
                bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect::<Vec<Quad>>()
            };
            (colors, count)
        }
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => (Vec::new(), 0),
    };
    let bits_addr = packed.checked_add(header_word(&header, 0)).and_then(|addr| addr.checked_add(table_len.saturating_mul(entry))).ok_or(unsupported(API, "読めない画素"))?;
    let bits = read_guest(win, env, bits_addr, host_len(layout.bytes()))?.ok_or(unsupported(API, "読めない画素"))?;
    let count = layout.width().checked_mul(layout.height()).and_then(|cells| usize::try_from(cells).ok()).ok_or(unsupported(API, "大きすぎるビットマップ"))?;
    let mut cells = Vec::with_capacity(count);
    let mut alpha = Vec::with_capacity(count);
    for index in 0..count {
        cells.push(pattern_color(&bits, layout, &colors, index).ok_or(state("画素の並び"))?);
        if depth == Depth::Rgb32 {
            alpha.push(pattern_alpha(&bits, layout, index));
        }
    }
    let pattern = Brush::Dib { width: layout.width(), height: layout.height(), cells: cells.into(), alpha: alpha.into() };
    let handle = win.gdi.insert(Object::Brush(pattern, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// COLORREF の色の単色のブラシを作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: その色の単色のブラシを作り、ハンドルを返す @test(sake::dcstate dcstate::the_default_host_matches_windows)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn solid_brush(win: &mut Windows, _api: &'static str, color: u32) -> Result<Reply, End> {
    let handle = win.gdi.insert(Object::Brush(Brush::Solid(color), Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// DC が選んでいる 8 ビットの DIB の色表の範囲 `start..start + count`。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないなら `End`
/// - 後: DC が選んでいる DIB のハンドルと、色表の範囲 `start..start + count` を表の長さで切り詰めたもの。色表の無い面なら `None`
/// - 失敗: 何も変えない
fn table_range(win: &Windows, api: &'static str, dc: u32, start: u32, count: u32) -> Result<Option<(Hgdi, usize, usize)>, End> {
    let current = dc_ref_of(win, api, dc)?;
    // 実機: 色表の無い面 (32 ビットの DIB・白黒の装置のビットマップ) は ERROR_INVALID_HANDLE で 0
    // (membad プローブの setdibct.dib32/mono)。白黒は読みでは黒・白の 2 項目を答えるが書きは失敗する。
    let Some(dib) = win.gdi.dib_of(current) else { return Ok(None) };
    if !matches!(dib.layout.depth(), Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8) {
        return Ok(None);
    }
    // 実機: 表を超える数は表の終わりで切り詰め、写した数を返す (membad プローブの tabrange —
    // 255+2 は 1・250+10 は 6・256 からは 0・300 は 256 に切り詰め)。
    let first = host_len(start).min(dib.palette.len());
    let end = first.saturating_add(host_len(count)).min(dib.palette.len());
    Ok(Some((current.bitmap().ok_or(state("DIB を選んだ DC のビットマップ"))?, first, end)))
}

/// # 契約
/// - 前: なし
/// - 拒む: 範囲が `table_range` の拒むものか、色を読めなければ `End`
/// - 後: 色表の範囲を読んだ色で置き換え、`count` を返す
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 色を読むために借りる。色表は変えない
/// - 順序: 全ての色を読み終えてから色表へ書く
fn set_dib_color_table(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, start, count, colors]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "SetDIBColorTable";
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの setdibct.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    let Some((bitmap, first, end)) = table_range(win, API, dc, start, count)? else {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    };
    let clamped = end.saturating_sub(first);
    let bytes = read_guest(win, env, colors, clamped.saturating_mul(4))?.ok_or(unsupported(API, "読めない色"))?;
    let palette = win.gdi.palette_mut(bitmap).ok_or(state("色表が無い"))?;
    for (slot, quad) in palette.get_mut(first..end).ok_or(state("色表の範囲"))?.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *slot = Quad::from_bytes(*quad);
    }
    Ok(Reply::Return(u32::try_from(clamped).unwrap_or(0)))
}

/// # 契約
/// - 前: なし
/// - 拒む: 範囲が `table_range` の拒むものなら `End`
/// - 後: 色表の範囲を RGBQUAD の並びで書き、`count` を返す。NULL の出力は ERROR_INVALID_PARAMETER で 0、書けない出力はエラーを変えずに 0
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_dib_color_table(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, start, count, colors]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetDIBColorTable";
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの dibct.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    // 実機は NULL の出力を色表の検査より先に検証する (membad プローブの dibct.out_null)。
    if colors == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    // 実機: 色表の無いビットマップ (32 ビットの DIB など) は ERROR_INVALID_HANDLE で 0 (membad プローブの dibct.control_dib)。
    // 白黒の装置のビットマップは色表を持ち、黒・白の 2 項目 (membad プローブの dibct.control/mono_content)。
    let current = dc_ref_of(win, API, dc)?;
    let mono: [Quad; 2] = [Quad::from_bytes([0, 0, 0, 0]), Quad::from_bytes([0xff, 0xff, 0xff, 0])];
    // 実機: 表を超える数は表の終わりで切り詰め、読んだ数を返す (membad プローブの tabrangeget)。
    let range = |len: usize| -> Result<std::ops::Range<usize>, End> {
        let first = host_len(start).min(len);
        let end = first.saturating_add(host_len(count)).min(len);
        Ok(first..end)
    };
    let palette: Option<Vec<Quad>> = match current.bitmap().and_then(|bitmap| win.gdi.bitmap(bitmap)) {
        Some(Bitmap::Dib(dib)) if matches!(dib.layout.depth(), Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8) => {
            Some(dib.palette.get(range(dib.palette.len())?).ok_or(state("色表の範囲"))?.to_vec())
        }
        Some(Bitmap::Device(device)) if device.format == Format::Mono => Some(mono.get(range(2)?).ok_or(state("白黒の色表の範囲"))?.to_vec()),
        _ => None,
    };
    let Some(palette) = palette else { return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0) };
    let written = palette.len();
    let bytes: Vec<u8> = palette.iter().flat_map(|quad| quad.bytes()).collect();
    if !write_guest(win, env, colors, &bytes)? {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(u32::try_from(written).unwrap_or(0)))
}
