//! gdi32 の関数の表と、オブジェクトの関数 (DC、DIB セクション、ブラシ、選択、削除、色表)。
//! 描画の関数は [`super::draw`]。

use kome::Resource;

use super::draw::{bit_blt, gdi_flush, get_pixel, intersect_clip_rect, pat_blt, select_clip_rgn, set_pixel, set_viewport_org_ex, set_window_org_ex};
use super::surface::{Depth, Layout, Quad, Rgb};
use super::{Bitmap, Brush, Dc, Dib, Hgdi, Object, Surface, device};
use crate::end::End;
use crate::guest::{PAGE, Va, align_up, host_len};
use crate::win::api::{Api, At, FALSE, TRUE, api, unsupported};
use crate::win::{Env, Reply, Windows, state};

/// 実装している gdi32 の関数。
pub static APIS: [Api; 19] = [
    api!("gdi32", "CreateCompatibleDC", create_compatible_dc, 1),
    api!("gdi32", "DeleteDC", delete_dc, 1),
    api!("gdi32", "CreateDIBSection", create_dib_section, 6),
    api!("gdi32", "SelectObject", select_object, 2),
    api!("gdi32", "DeleteObject", delete_object, 1),
    api!("gdi32", "GetObjectA", get_object_a, 3),
    api!("gdi32", "CreateSolidBrush", create_solid_brush, 1),
    api!("gdi32", "GetStockObject", get_stock_object, 1),
    api!("gdi32", "PatBlt", pat_blt, 6),
    api!("gdi32", "BitBlt", bit_blt, 9),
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
/// BITMAP の大きさ。
const BITMAP_LEN: u32 = 24;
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
    let state = Dc { surface: Surface::Bitmap(win.gdi.default_bitmap()), brush: win.gdi.white_brush(), viewport: (0, 0), window: (0, 0), clip: None, system: None, palette: win.gdi.default_palette() };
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
    win.gdi.remove(Hgdi(dc));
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
    let mapped = align_up(layout.bytes(), PAGE).ok_or(End::Limit(Resource::BackingBytes))?;
    let bits = win.allocate(env, mapped, crate::win::vm::Origin::DibBits)?.map_err(End::Limit)?;
    if bits_out != 0 && !write_guest(win, env, bits_out, &bits.get().to_le_bytes())? {
        win.release(env, bits)?;
        return Err(unsupported(API, "書けない ppvBits"));
    }
    let dib = Dib { bits, mapped, layout, palette };
    let handle = win.gdi.insert(Object::Bitmap(Bitmap::Dib(dib), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、選べないハンドル (パレットを含む)、別の DC に選んであるビットマップ、ウィンドウの DC へのビットマップなら `End`
/// - 後: ビットマップなら前のビットマップを放して新しいものを DC に選び、ブラシなら DC のブラシを替え、前に選んでいたもののハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 変えうる win.gdi — ビットマップの持ち主を替えた後で DC が無いと分かる (内部の不変条件の違反)
/// - 順序: 前のビットマップを放してから新しいビットマップの持ち主を DC にする
fn select_object(win: &mut Windows, _: &mut Env<'_>, _: At, [dc, object]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "SelectObject";
    let current = dc_of(win, API, dc)?;
    let (object, dc) = (Hgdi(object), Hgdi(dc));
    let selects_bitmap = match win.gdi.get(object) {
        Some(Object::Bitmap(Bitmap::Default, _)) => true,
        Some(Object::Bitmap(Bitmap::Device { .. }, _)) => return Err(unsupported(API, "画面と同じ形式のビットマップ")),
        Some(Object::Bitmap(Bitmap::Dib(_), owner)) => {
            if owner.is_some_and(|owner| owner != dc) {
                return Err(unsupported(API, "別の DC に選んであるビットマップ"));
            }
            true
        }
        Some(Object::Brush(_)) => false,
        Some(Object::Palette(_)) => return Err(unsupported(API, "パレット (SelectPalette で選ぶ)")),
        Some(Object::Dc(_)) | None => return Err(unsupported(API, "選べないハンドル")),
    };
    let old = if selects_bitmap {
        let selected = current.bitmap().ok_or(unsupported(API, "ウィンドウの DC へのビットマップ"))?;
        win.gdi.set_owner(selected, None);
        if !win.gdi.is_stock(object) {
            win.gdi.set_owner(object, Some(dc));
        }
        selected
    } else {
        current.brush
    };
    let state = win.gdi.dc_mut(dc).ok_or(state("選んだ DC が無い"))?;
    if selects_bitmap {
        state.surface = Surface::Bitmap(object);
    } else {
        state.brush = object;
    }
    Ok(Reply::Return(old.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC のハンドル、DC に選んであるビットマップかブラシなら `End`
/// - 後: 標準のオブジェクトなら消さずに TRUE、無いハンドルなら FALSE。他は消して、DIB ならそのメモリを解放して TRUE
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
        None => return Ok(Reply::Return(FALSE)),
        Some(Object::Dc(_)) => Some(unsupported(API, "DC のハンドル")),
        Some(Object::Bitmap(_, selected)) => selected.map(|_| unsupported(API, "DC に選んであるビットマップ")),
        Some(Object::Brush(_)) => win.gdi.brush_in_use(object).then(|| unsupported(API, "DC に選んであるブラシ")),
        Some(Object::Palette(_)) => win.gdi.palette_in_use(object).then(|| unsupported(API, "DC に選んであるパレット")),
    };
    if let Some(end) = refusal {
        return Err(end);
    }
    if let Some(Object::Bitmap(Bitmap::Dib(dib), _)) = win.gdi.remove(object) {
        win.release(env, dib.bits)?;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: ビットマップ以外か既定の 1 ビットのビットマップ、出力先が NULL、BITMAP 以外の大きさ、書けない出力先なら `End`
/// - 後: BITMAP (型 0、幅、正の高さ、4 バイトへ揃えた行の幅、planes 1 とビット数、画素の場所) を書いて、その大きさを返す
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_object_a(win: &mut Windows, env: &mut Env<'_>, _: At, [object, size, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetObjectA";
    // 高さは向きに関わらず正 (Windows 実機)。DIB の行の幅は 4 バイトの境へ揃えた DIB の行の幅。
    if let Some(entries) = win.gdi.palette(Hgdi(object)) {
        return super::palette::palette_object(win, env, entries, size, out);
    }
    let words = match win.gdi.bitmap(Hgdi(object)) {
        Some(Bitmap::Dib(dib)) => {
            let layout = dib.layout;
            [0, layout.width(), layout.height(), layout.stride(), u32::from(layout.depth().bits()) << 16 | 1, dib.bits.get()]
        }
        Some(Bitmap::Device { width, height }) => device::object(*width, *height),
        Some(Bitmap::Default) => return Err(unsupported(API, "既定の 1 ビットのビットマップ")),
        None => return Err(unsupported(API, "ビットマップ以外のオブジェクト")),
    };
    if out == 0 {
        return Err(unsupported(API, "出力先が NULL"));
    }
    if size != BITMAP_LEN {
        return Err(unsupported(API, "BITMAP 以外の大きさ (DIBSECTION など)"));
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    if !write_guest(win, env, out, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(BITMAP_LEN))
}

/// # 契約
/// - 前: なし
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: その色の単色のブラシを作り、ハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_solid_brush(win: &mut Windows, _: &mut Env<'_>, _: At, [color]: [u32; 1]) -> Result<Reply, End> {
    let color = Rgb::from_colorref(color).ok_or(unsupported("CreateSolidBrush", "PALETTEINDEX・PALETTERGB の色"))?;
    let handle = win.gdi.insert(Object::Brush(Brush::Solid(color))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: ブラシ以外の標準のオブジェクトなら `End`
/// - 後: その番号の標準のブラシのハンドル
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_stock_object(win: &mut Windows, _: &mut Env<'_>, _: At, [index]: [u32; 1]) -> Result<Reply, End> {
    let handle = win.gdi.stock(index).ok_or(unsupported("GetStockObject", "ブラシと DEFAULT_PALETTE 以外の標準のオブジェクト"))?;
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
        Some(Bitmap::Default | Bitmap::Device { .. }) | None => return Err(state("色表が無い")),
    };
    let bytes: Vec<u8> = palette.iter().flat_map(|quad| quad.bytes()).collect();
    if !write_guest(win, env, colors, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(count))
}
