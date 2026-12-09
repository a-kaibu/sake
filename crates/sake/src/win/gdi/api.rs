//! gdi32 の関数の表と、オブジェクトの関数 (DC、DIB セクション、ブラシ、選択、削除、色表)。
//! 描画の関数は [`super::draw`]。

use kome::Resource;

use super::draw::{bit_blt, gdi_flush, get_pixel, intersect_clip_rect, pat_blt, select_clip_rgn, set_pixel, set_viewport_org_ex, set_window_org_ex};
use super::surface::{Depth, Layout, Quad, Rgb, from_raw};
use super::{Bitmap, Brush, Dc, Dib, Hgdi, Life, Object, Surface};
use crate::end::End;
use crate::win::error::WinError;
use crate::guest::{PAGE, Va, align_up, host_len};
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::{Env, Reply, Windows, state};

/// 実装している gdi32 の関数。
pub static APIS: [Api; 20] = [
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
    api!("gdi32", "GdiAlphaBlend", gdi_alpha_blend, 11),
    api!("gdi32", "SetPixel", set_pixel, 4),
    api!("gdi32", "GetPixel", get_pixel, 3),
    api!("gdi32", "SetViewportOrgEx", set_viewport_org_ex, 4),
    api!("gdi32", "SetWindowOrgEx", set_window_org_ex, 4),
    api!("gdi32", "IntersectClipRect", intersect_clip_rect, 5),
    api!("gdi32", "SelectClipRgn", select_clip_rgn, 2),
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
/// 8 ビットの色表の最大の数。
const MAX_COLORS: u32 = 256;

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

/// DC のハンドル。DC でなければ扱わない使い方。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドルなら `End`
/// - 後: そのハンドルの DC の写し
/// - 失敗: 何も変えない
pub(super) fn dc_of(win: &Windows, api: &'static str, handle: u32) -> Result<Dc, End> {
    win.gdi.dc(Hgdi(handle)).ok_or(unsupported(api, "DC でないハンドル"))
}

/// # 契約
/// - 前: なし
/// - 拒む: メモリ DC と互換の DC か DC でないハンドルなら `End`。DC を作れなければ `Limit(Objects)`
/// - 後: NULL (画面)、画面かウィンドウの DC と互換の、既定のビットマップと白いブラシを選んだ DC を作り、そのハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_compatible_dc(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    // 画面とウィンドウの DC は同じ 32 ビットの形式なので、NULL (画面) と同じ DC を作る。
    // 型紙の枝の中から抜けると Flux が止まるので、止める理由を決めてから抜ける。
    let refusal = match win.gdi.dc(Hgdi(dc)).map(|state| state.surface) {
        Some(Surface::Screen | Surface::Window(_)) => None,
        Some(Surface::Bitmap(_)) => Some(unsupported("CreateCompatibleDC", "メモリ DC と互換の DC")),
        None => (dc != 0).then(|| unsupported("CreateCompatibleDC", "DC でないハンドル")),
    };
    if let Some(end) = refusal {
        return Err(end);
    }
    let state = win.gdi.new_dc(Surface::Bitmap(win.gdi.default_bitmap()), None);
    let handle = win.gdi.insert(Object::Dc(state)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないか、ウィンドウの DC (ReleaseDC・EndPaint で返す) なら `End`
/// - 後: 選んでいたビットマップを放し、DC を消して TRUE
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn delete_dc(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    let state = dc_of(win, "DeleteDC", dc)?;
    let bitmap = state.bitmap().ok_or(unsupported("DeleteDC", "ウィンドウの DC (ReleaseDC・EndPaint で返す)"))?;
    win.gdi.set_owner(bitmap, None);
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
/// - 拒む: DIB_PAL_COLORS、ファイルの写像、読めない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、8・16・24・32 以外のビット数、BI_RGB 以外の圧縮、形の作れない大きさ、256 を超える色、書けない ppvBits なら `End`。場所やオブジェクトが尽きれば `Limit`
/// - 後: ページの境へ揃えた読み書きできるゲストのメモリを確保し、ppvBits へその場所を書いて、DIB のビットマップを作りハンドルを返す
/// - 変える: env, win.gdi, win.allocations
/// - 失敗: 変えうる env, win.allocations — 見出しを読むために借りる。確保した後で ppvBits を書けなければ確保を戻してから止まる。オブジェクトが尽きれば確保したメモリが残る
/// - 順序: メモリを確保してから ppvBits を書き、その後でビットマップを作る
fn create_dib_section(win: &mut Windows, env: &mut Env<'_>, _: At, [_dc, info, usage, bits_out, section, _offset]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "CreateDIBSection";
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(API, "DIB_PAL_COLORS"));
    }
    if section != 0 {
        return Err(unsupported(API, "ファイルの写像の指定"));
    }
    let header = read_guest(win, env, info, HEADER_LEN)?.ok_or(unsupported(API, "読めない BITMAPINFO"))?;
    if header_word(&header, 0) != 40 {
        return Err(unsupported(API, "BITMAPINFOHEADER 以外の見出し"));
    }
    let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
    if u16::from_le_bytes([planes_low, planes_high]) != 1 {
        return Err(unsupported(API, "planes が 1 でない"));
    }
    let depth = Depth::from_bits(u16::from_le_bytes([bits_low, bits_high])).ok_or(unsupported(API, "8・16・24・32 以外のビット数"))?;
    if header_word(&header, 16) != BI_RGB {
        return Err(unsupported(API, "BI_RGB 以外の圧縮"));
    }
    let width = header_word(&header, 4).cast_signed();
    let height = header_word(&header, 8).cast_signed();
    let layout = Layout::new(width, height, depth).ok_or(unsupported(API, "幅が正でないか高さが 0 か大きすぎる DIB"))?;
    let palette = match depth {
        Depth::Indexed8 => {
            let used = header_word(&header, 32);
            let count = if used == 0 { MAX_COLORS } else { used };
            if count > MAX_COLORS {
                return Err(unsupported(API, "256 を超える色の数"));
            }
            let table = info.checked_add(40).ok_or(unsupported(API, "読めない BITMAPINFO"))?;
            let bytes = read_guest(win, env, table, host_len(count.saturating_mul(4)))?.ok_or(unsupported(API, "読めない BITMAPINFO"))?;
            bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect()
        }
        Depth::Rgb555 | Depth::Rgb24 | Depth::Rgb32 => Vec::new(),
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

/// SelectObject で選ぶものの種類。
#[derive(Clone, Copy)]
enum Selected {
    /// ビットマップ (メモリ DC の描く先)。
    Bitmap,
    /// ブラシ。
    Brush,
    /// ペン。
    Pen,
    /// 論理フォント。
    Font,
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない (フォントを NULL の DC に選ぶ他)、選べないハンドル (作ったパレット・色空間を含む)、選んだまま消したペン、別の DC に選んであるビットマップ、ウィンドウの DC へのビットマップなら `End`
/// - 後: ビットマップなら前のビットマップを放して新しいものを DC に選び、ブラシ・ペン・フォントなら DC のブラシ・ペン・フォントを替え、前に選んでいたもののハンドルを返す (ペンは初め BLACK_PEN、フォントは初め SYSTEM_FONT。最後のエラーは変えない)。消したフォントは選ばずに NULL、フォントを NULL の DC に選べば ERROR_INVALID_HANDLE で NULL、DeleteDC で消した DC なら ERROR_INVALID_PARAMETER で NULL、標準のパレットは ERROR_INVALID_FUNCTION で NULL @test(the_gdi_scenario_matches_windows) @test(the_stock_scenario_translated_matches_windows) @test(sake::fontselect fontselect::the_default_host_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env, win.gdi — ビットマップの持ち主を替えた後で DC が無いと分かる (内部の不変条件の違反)。最後のエラーを書く途中で止まる
/// - 順序: 前のビットマップを放してから新しいビットマップの持ち主を DC にする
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
    let current = dc_of(win, API, dc)?;
    let (object, dc) = (Hgdi(object), Hgdi(dc));
    // 標準のパレットは選べず、ERROR_INVALID_FUNCTION で NULL (guest/fontselect.golden の memory.stock15)。
    if win.gdi.is_stock(object) && matches!(win.gdi.get(object), Some(Object::Palette(_))) {
        return win.fail(env, at.thread, WinError::INVALID_FUNCTION, 0);
    }
    let selected = match win.gdi.get(object) {
        Some(Object::Bitmap(Bitmap::Default, _)) => Selected::Bitmap,
        Some(Object::Bitmap(Bitmap::Device(_), owner)) => {
            // 別の DC に選んである装置のビットマップは選べず、NULL を返して最後のエラーを変えない (guest/devbitmap.golden の select.other)。
            if owner.is_some_and(|owner| owner != dc) {
                return Ok(Reply::Return(0));
            }
            Selected::Bitmap
        }
        Some(Object::Bitmap(Bitmap::Dib(_), owner)) => {
            if owner.is_some_and(|owner| owner != dc) {
                return Err(unsupported(API, "別の DC に選んであるビットマップ"));
            }
            Selected::Bitmap
        }
        Some(Object::Brush(_)) => Selected::Brush,
        Some(Object::Pen(_, Life::Live)) => Selected::Pen,
        Some(Object::Pen(_, Life::Deleted)) => return Err(unsupported(API, "選んだまま消したペン")),
        Some(Object::Font(_, Life::Live)) => Selected::Font,
        // 消したフォントは選べず、NULL を返して最後のエラーを変えない (guest/fontselect.golden の deleted.select)。
        Some(Object::Font(_, Life::Deleted)) => return Ok(Reply::Return(0)),
        Some(Object::Palette(_)) => return Err(unsupported(API, "パレット (SelectPalette で選ぶ)")),
        Some(Object::Dc(_) | Object::ColorSpace) | None => return Err(unsupported(API, "選べないハンドル")),
    };
    let old = match selected {
        Selected::Bitmap => {
            let previous = current.bitmap().ok_or(unsupported(API, "ウィンドウの DC へのビットマップ"))?;
            win.gdi.set_owner(previous, None);
            if !win.gdi.is_stock(object) {
                win.gdi.set_owner(object, Some(dc));
            }
            previous
        }
        Selected::Brush => current.brush,
        Selected::Pen => current.pen,
        Selected::Font => current.font,
    };
    let state = win.gdi.dc_mut(dc).ok_or(state("選んだ DC が無い"))?;
    match selected {
        Selected::Bitmap => state.surface = Surface::Bitmap(object),
        Selected::Brush => state.brush = object,
        Selected::Pen => state.pen = object,
        Selected::Font => state.font = object,
    }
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
        None | Some(Object::Pen(_, Life::Deleted) | Object::Font(_, Life::Deleted)) => return Ok(Reply::Return(FALSE)),
        Some(Object::Dc(_)) => Some(unsupported(API, "DC のハンドル")),
        Some(Object::Bitmap(_, selected)) => selected.map(|_| unsupported(API, "DC に選んであるビットマップ")),
        Some(Object::Brush(_)) => win.gdi.brush_in_use(object).then(|| unsupported(API, "DC に選んであるブラシ")),
        Some(Object::Palette(_)) => win.gdi.palette_in_use(object).then(|| unsupported(API, "DC に選んであるパレット")),
        Some(Object::Pen(_, Life::Live) | Object::Font(_, Life::Live)) => None,
        Some(Object::ColorSpace) => Some(unsupported(API, "標準でない色空間")),
    };
    if let Some(end) = refusal {
        return Err(end);
    }
    // 消したフォントは、選んでいてもいなくても GetObjectType が OBJ_FONT のまま残る (guest/fontselect.golden の delete.*)。
    if win.gdi.pen_in_use(object) || matches!(win.gdi.get(object), Some(Object::Font(..))) {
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
    let color = Rgb::from_colorref(color).ok_or(unsupported(API, "PALETTEINDEX・PALETTERGB の色"))?;
    let handle = win.gdi.insert(Object::Brush(Brush::Hatch(color, style))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// ビットマップの模様の色 `index` (上から下の行順の行・列) を、詰めた DIB の画素から読む。
///
/// # 契約
/// - 前: 画素は `layout` の並びで `bits` の先頭から置いてある
/// - 拒む: 形式の読めない画素 (色表の外の番号) なら `None`
/// - 後: 見た目の行 `index / 8`・列 `index % 8` の画素の色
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
/// - 前: なし
/// - 拒む: DIB_PAL_COLORS、読めない BITMAPINFO・画素、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、32 以外のビット数、BI_RGB 以外の圧縮、8x8 より小さいビットマップ、色表の外の番号の画素なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: NULL なら 0。他はビットマップの左上の 8x8 (見た目の行順) を写した模様のブラシを作りハンドルを返す。ブラシは写しなので元のビットマップを消しても残る (guest/gdipat.golden)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 見出しと画素を読むために借りる
fn create_dib_pattern_brush_pt(win: &mut Windows, env: &mut Env<'_>, _: At, [packed, usage]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "CreateDIBPatternBrushPt";
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(API, "DIB_PAL_COLORS"));
    }
    if packed == 0 {
        return Ok(Reply::Return(0));
    }
    let header = read_guest(win, env, packed, HEADER_LEN)?.ok_or(unsupported(API, "読めない BITMAPINFO"))?;
    if header_word(&header, 0) != 40 {
        return Err(unsupported(API, "BITMAPINFOHEADER 以外の見出し"));
    }
    let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
    if u16::from_le_bytes([planes_low, planes_high]) != 1 {
        return Err(unsupported(API, "planes が 1 でない"));
    }
    let depth = Depth::from_bits(u16::from_le_bytes([bits_low, bits_high])).ok_or(unsupported(API, "8・16・24・32 以外のビット数"))?;
    if header_word(&header, 16) != BI_RGB {
        return Err(unsupported(API, "BI_RGB 以外の圧縮"));
    }
    let width = header_word(&header, 4).cast_signed();
    let height = header_word(&header, 8).cast_signed();
    let layout = Layout::new(width, height, depth).ok_or(unsupported(API, "幅が正でないか高さが 0 か大きすぎる DIB"))?;
    if layout.width() < 8 || layout.height() < 8 {
        return Err(unsupported(API, "8x8 より小さいビットマップ"));
    }
    let (colors, table_len) = match depth {
        Depth::Indexed8 => {
            let used = header_word(&header, 32);
            let count = if used == 0 { MAX_COLORS } else { used };
            let table = packed.checked_add(40).ok_or(unsupported(API, "読めない BITMAPINFO"))?;
            let bytes = read_guest(win, env, table, host_len(count.saturating_mul(4)))?.ok_or(unsupported(API, "読めない BITMAPINFO"))?;
            (bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect::<Vec<Quad>>(), count)
        }
        Depth::Rgb555 | Depth::Rgb24 | Depth::Rgb32 => (Vec::new(), 0),
    };
    let bits_addr = packed.checked_add(40).and_then(|addr| addr.checked_add(table_len.saturating_mul(4))).ok_or(unsupported(API, "読めない画素"))?;
    let bits = read_guest(win, env, bits_addr, host_len(layout.bytes()))?.ok_or(unsupported(API, "読めない画素"))?;
    let mut pattern = [Rgb { red: 0, green: 0, blue: 0 }; 64];
    for (index, cell) in pattern.iter_mut().enumerate() {
        *cell = pattern_color(&bits, layout, &colors, index).ok_or(unsupported(API, "色表の外の番号の画素"))?;
    }
    let handle = win.gdi.insert(Object::Brush(Brush::Dib(pattern))).ok_or(End::Limit(Resource::Objects))?;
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
pub(super) fn solid_brush(win: &mut Windows, api: &'static str, color: u32) -> Result<Reply, End> {
    let color = Rgb::from_colorref(color).ok_or(unsupported(api, "PALETTEINDEX・PALETTERGB の色"))?;
    let handle = win.gdi.insert(Object::Brush(Brush::Solid(color))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// DC が選んでいる 8 ビットの DIB の色表の範囲 `start..start + count`。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でない、8 ビットの DIB を選んでいない、色表を超える範囲なら `End`
/// - 後: DC が選んでいる DIB のハンドルと、色表の範囲 `start..start + count`
/// - 失敗: 何も変えない
fn table_range(win: &Windows, api: &'static str, dc: u32, start: u32, count: u32) -> Result<(Hgdi, usize, usize), End> {
    let current = dc_of(win, api, dc)?;
    let dib = win.gdi.dib_of(&current).ok_or(unsupported(api, "色表の無い DIB"))?;
    if dib.layout.depth() != Depth::Indexed8 {
        return Err(unsupported(api, "色表の無い DIB"));
    }
    let first = host_len(start);
    let end = first.checked_add(host_len(count)).filter(|end| *end <= dib.palette.len()).ok_or(unsupported(api, "色表を超える範囲"))?;
    Ok((current.bitmap().ok_or(state("DIB を選んだ DC のビットマップ"))?, first, end))
}

/// # 契約
/// - 前: なし
/// - 拒む: 範囲が `table_range` の拒むものか、色を読めなければ `End`
/// - 後: 色表の範囲を読んだ色で置き換え、`count` を返す
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 色を読むために借りる。色表は変えない
/// - 順序: 全ての色を読み終えてから色表へ書く
fn set_dib_color_table(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, start, count, colors]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "SetDIBColorTable";
    let (bitmap, first, end) = table_range(win, API, dc, start, count)?;
    let bytes = read_guest(win, env, colors, end.saturating_sub(first).saturating_mul(4))?.ok_or(unsupported(API, "読めない色"))?;
    let palette = win.gdi.palette_mut(bitmap).ok_or(state("色表が無い"))?;
    for (slot, quad) in palette.get_mut(first..end).ok_or(state("色表の範囲"))?.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *slot = Quad::from_bytes(*quad);
    }
    Ok(Reply::Return(count))
}

/// # 契約
/// - 前: なし
/// - 拒む: 範囲が `table_range` の拒むものか、書けない出力先なら `End`
/// - 後: 色表の範囲を RGBQUAD の並びで書き、`count` を返す
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_dib_color_table(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, start, count, colors]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetDIBColorTable";
    let (bitmap, first, end) = table_range(win, API, dc, start, count)?;
    let palette = match win.gdi.bitmap(bitmap) {
        Some(Bitmap::Dib(dib)) => dib.palette.get(first..end).ok_or(state("色表の範囲"))?.to_vec(),
        Some(Bitmap::Default | Bitmap::Device(_)) | None => return Err(state("色表が無い")),
    };
    let bytes: Vec<u8> = palette.iter().flat_map(|quad| quad.bytes()).collect();
    if !write_guest(win, env, colors, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(count))
}

/// 1 つの画素の 4 つの道を、割合 127/255 の丸めで混ぜる `(a*x + 127) / 255`。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: `(x*scale + 127) / 255` の整数の商
fn scale255(x: u32, scale: u32) -> Option<u32> {
    u32::try_from((u64::from(x).checked_mul(u64::from(scale))?.checked_add(127)?).checked_div(255)?).ok()
}

/// GDI の AlphaBlend (msimg32 の AlphaBlend が呼ぶ gdi32 のもの): 転送元の画素をアルファで転送先に混ぜる。
///
/// 実機で測った規則:
/// - 転送元と転送先はどちらも 32 ビットの DIB の面に限る (それ以外は測っていない)。
/// - 幅か高さが負なら FALSE、0 なら何もせず TRUE。大きさが違っても転写し、範囲の外でも TRUE。
/// - フラグ無し (定数だけ): 4 つの道のどれも `(s*c + d*(255-c) + 127) / 255`。はみ出ない。
/// - AC_SRC_ALPHA: 転送元をまず定数で `(x*c + 127) / 255` に縮めてから、道ごとに
///   `(sp + (d*(255-sa) + 127) / 255) % 256` (はみ出ると回り込む)。縮めたアルファが 0 の画素は転送先のまま。
///   アルファの道も同じ形で、`sp` に縮めたアルファを使う。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドル、DIB でない面、32 ビットでない面、範囲を読み書きできなければ `End`
/// - 後: 混ぜたら TRUE。幅か高さが負なら FALSE、0 なら何もせず TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env, win
fn gdi_alpha_blend(win: &mut Windows, env: &mut Env<'_>, _: At, args: [u32; 11]) -> Result<Reply, End> {
    const API: &str = "GdiAlphaBlend";
    let [dc, x, y, width, height, source_dc, sx, sy, swidth, sheight, blend] = args;
    if width.cast_signed() < 0 || height.cast_signed() < 0 {
        return Ok(Reply::Return(FALSE));
    }
    if width == 0 || height == 0 {
        return Ok(Reply::Return(TRUE));
    }
    let target_dc = dc_of(win, API, dc)?;
    let source_dc_ref = dc_of(win, API, source_dc)?;
    let dib_of = |win: &Windows, dc: &super::Dc| -> Result<super::Dib, End> {
        let super::Surface::Bitmap(handle) = dc.surface else { return Err(unsupported(API, "ビットマップでない面")) };
        let Some(super::Bitmap::Dib(dib)) = win.gdi.bitmap(handle) else { return Err(unsupported(API, "DIB でないビットマップ")) };
        Ok(dib.clone())
    };
    let target = dib_of(win, &target_dc)?;
    let source = dib_of(win, &source_dc_ref)?;
    if target.layout.depth() != Depth::Rgb32 || source.layout.depth() != Depth::Rgb32 {
        return Err(unsupported(API, "32 ビットでない面"));
    }
    let constant = (blend >> 16) & 0xFF;
    let perpixel = blend >> 24 & 1 == 1;
    let row_bytes = |layout: &Layout| usize::try_from(layout.stride()).map_err(|_| state("行の幅"));
    // 装置の行からメモリの行へ: 下から上なら裏返す。
    let memory_row = |layout: &Layout, row: i64| -> Option<i64> {
        let height = i64::from(layout.height());
        if row < 0 || row >= height {
            return None;
        }
        if layout.top_down() { Some(row) } else { height.checked_sub(1).and_then(|height| height.checked_sub(row)) }
    };
    // 転送先の矩形のうち面の内側だけを塗る。転送元の外は 0 とみなす。
    let dx0 = i64::from(x.cast_signed());
    let dy0 = i64::from(y.cast_signed());
    let tw = i64::from(target.layout.width());
    let th = i64::from(target.layout.height());
    let stride_t = row_bytes(&target.layout)?;
    let stride_s = row_bytes(&source.layout)?;
    let sw = i64::from(source.layout.width());
    let _sh = i64::from(source.layout.height());
    let read_pixel = |win: &Windows, env: &mut Env<'_>, dib: &super::Dib, stride: usize, row: i64, col: i64, width: i64| -> Result<[u8; 4], End> {
        if col < 0 || col >= width {
            return Ok([0; 4]);
        }
        let Some(mem_row) = memory_row(&dib.layout, row) else { return Ok([0; 4]) };
        let offset = usize::try_from(mem_row).ok().and_then(|row| row.checked_mul(stride)).and_then(|row| row.checked_add(usize::try_from(col).ok()?.checked_mul(4)?)).ok_or(state("画素の位置"))?;
        let addr = usize::try_from(dib.bits.get()).ok().and_then(|bits| bits.checked_add(offset)).ok_or(state("画素のアドレス"))?;
        let mut pixel = [0u8; 4];
        let read = read_guest(win, env, u32::try_from(addr).map_err(|_| state("画素のアドレス"))?, 4)?;
        if let Some(bytes) = read {
            pixel.copy_from_slice(&bytes);
        }
        Ok(pixel)
    };
    let width = i64::from(width);
    let height = i64::from(height);
    let swidth = i64::from(swidth);
    let sheight = i64::from(sheight);
    for row in 0..height {
        for col in 0..width {
            let device_x = dx0.checked_add(col).ok_or(state("転送先の位置"))?;
            let device_y = dy0.checked_add(row).ok_or(state("転送先の位置"))?;
            if device_x < 0 || device_x >= tw || device_y < 0 || device_y >= th {
                continue;
            }
            // 転送元の画素: 大きさが違うときは端に近い方へ写す (整数の最近傍)。
            let src_x = i64::from(sx.cast_signed()).checked_add(col.checked_mul(swidth).and_then(|v| v.checked_div(width)).ok_or(state("転送元の位置"))?).ok_or(state("転送元の位置"))?;
            let src_y = i64::from(sy.cast_signed()).checked_add(row.checked_mul(sheight).and_then(|v| v.checked_div(height)).ok_or(state("転送元の位置"))?).ok_or(state("転送元の位置"))?;
            let spx = read_pixel(win, env, &source, stride_s, src_y, src_x, sw)?;
            let Some(mem_row) = memory_row(&target.layout, device_y) else { continue };
            let offset = usize::try_from(mem_row).ok().and_then(|row| row.checked_mul(stride_t)).and_then(|row| row.checked_add(usize::try_from(device_x).ok()?.checked_mul(4)?)).ok_or(state("画素の位置"))?;
            let addr = usize::try_from(target.bits.get()).ok().and_then(|bits| bits.checked_add(offset)).ok_or(state("画素のアドレス"))?;
            let addr = u32::try_from(addr).map_err(|_| state("画素のアドレス"))?;
            let mut dpx = [0u8; 4];
            if let Some(bytes) = read_guest(win, env, addr, 4)? {
                dpx.copy_from_slice(&bytes);
            }
            let [sb, sg, sr, sa0] = spx;
            let [db, dg, dr, da] = dpx;
            let out = if perpixel {
                // 転送元を定数で縮めてから、ピクセル毎のアルファで混ぜる。
                let scale_ch = |v: u8| -> Result<u8, End> {
                    u8::try_from(scale255(u32::from(v), constant).ok_or(state("画素の道"))? & 0xFF).map_err(|_| state("画素の道"))
                };
                let (sb, sg, sr, sa) = (scale_ch(sb)?, scale_ch(sg)?, scale_ch(sr)?, scale_ch(sa0)?);
                if sa == 0 {
                    continue;
                }
                let complement = 255u32.checked_sub(u32::from(sa)).ok_or(state("アルファの補"))?;
                let blend_ch = |sc: u8, dch: u8| -> Result<u8, End> {
                    let mixed = u32::from(sc).checked_add(scale255(u32::from(dch), complement).ok_or(state("画素の道"))?).ok_or(state("合成の和"))?;
                    u8::try_from(mixed & 0xFF).map_err(|_| state("画素の道"))
                };
                [blend_ch(sb, db)?, blend_ch(sg, dg)?, blend_ch(sr, dr)?, blend_ch(sa, da)?]
            } else {
                let complement = 255u32.checked_sub(constant).ok_or(state("定数の補"))?;
                let blend_ch = |sc: u8, dch: u8| -> Result<u8, End> {
                    let weighted = u32::from(sc).checked_mul(constant).ok_or(state("合成の積"))?;
                    let mixed = u32::from(dch).checked_mul(complement).and_then(|v| v.checked_add(weighted)).and_then(|v| v.checked_add(127)).and_then(|v| v.checked_div(255)).ok_or(state("合成の商"))?;
                    u8::try_from(mixed & 0xFF).map_err(|_| state("画素の道"))
                };
                [blend_ch(sb, db)?, blend_ch(sg, dg)?, blend_ch(sr, dr)?, blend_ch(sa0, da)?]
            };
            write_guest(win, env, addr, &out)?;
        }
    }
    Ok(Reply::Return(TRUE))
}
