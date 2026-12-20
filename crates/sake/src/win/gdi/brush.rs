//! ブラシを作る関数: CreateSolidBrush・CreateHatchBrush・CreateDIBPatternBrushPt。

use sake_cpu::integer::low_u16;
use kome::Resource;

use super::api::{BI_RGB, DIB_RGB_COLORS, HEADER_LEN, header_word, read_guest};
use super::surface::{Depth, Layout, Quad, Rgb, from_raw};
use super::{Brush, Life, Object};
use crate::end::End;
use crate::guest::host_len;
use crate::win::api::{At, unsupported};
use crate::win::{Env, Reply, Windows, state};

/// # 契約
/// - 前: なし
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: その色の単色のブラシを作り、ハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn create_solid_brush(win: &mut Windows, _: &mut Env<'_>, _: At, [color]: [u32; 1]) -> Result<Reply, End> {
    solid_brush(win, "CreateSolidBrush", color)
}

/// # 契約
/// - 前: なし
/// - 拒む: PALETTEINDEX・PALETTERGB の色なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 網かけのブラシを作りハンドルを返す。負の形は NULL、6 も作れる (guest/gdihatch.golden)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn create_hatch_brush(win: &mut Windows, _: &mut Env<'_>, _: At, [style, color]: [u32; 2]) -> Result<Reply, End> {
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
    let width = crate::guest::host_len(layout.width());
    let row = index.checked_div(width).unwrap_or(0);
    let column = index.checked_rem(width).unwrap_or(0);
    let height = crate::guest::host_len(layout.height());
    let memory_row = if layout.top_down() { row } else { height.saturating_sub(1).saturating_sub(row) };
    let stride = crate::guest::host_len(layout.stride());
    let at = memory_row.wrapping_mul(stride).wrapping_add(column.wrapping_mul(4)).wrapping_add(3);
    bits.get(at).copied().unwrap_or(0)
}

/// ビットマップの模様の画素 `index` (上から下の行順) の生の値を読む。
///
/// # 契約
/// - 前: 画素は `layout` の並びで `bits` の先頭から置いてある
/// - 拒む: 並びの読めない画素なら `None`
/// - 後: 見た目の行・列の画素の生の値
fn pattern_raw(bits: &[u8], layout: Layout, index: usize) -> Option<u32> {
    let width = usize::try_from(layout.width()).ok()?;
    let row = index.checked_div(width)?;
    let column = u32::try_from(index.checked_rem(width)?).ok()?;
    let height = usize::try_from(layout.height()).ok()?;
    let memory_row = if layout.top_down() { row } else { height.checked_sub(1)?.checked_sub(row)? };
    let stride = usize::try_from(layout.stride()).ok()?;
    let start = memory_row.checked_mul(stride)?;
    let bytes = bits.get(start..start.checked_add(stride)?)?;
    super::dibcopy::row_pixel(bytes, column, layout.depth())
}

/// ビットマップの模様の色 `index` (上から下の行順) を、詰めた DIB の画素から読む。
///
/// # 契約
/// - 前: 画素は `layout` の並びで `bits` の先頭から置いてある
/// - 拒む: 並びの読めない画素なら `None`
/// - 後: 見た目の行・列の画素の色
fn pattern_color(bits: &[u8], layout: Layout, palette: &[Quad], index: usize) -> Option<Rgb> {
    Some(from_raw(pattern_raw(bits, layout, index)?, layout.depth(), palette))
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない BITMAPINFO・画素、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、BI_RGB 以外の圧縮、幅が正でないか高さが 0 か大きすぎる DIB、大きすぎるビットマップなら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: NULL なら 0。他はビットマップ全体 (見た目の行順) を写した模様のブラシを作りハンドルを返す。模様はビットマップ自身の幅と高さで並ぶ (kikizake gdi — 8x8 より小さくても大きくてもその大きさ)。ブラシは写しなので元のビットマップを消しても残る (guest/gdipat.golden)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 見出しと画素を読むために借りる
pub(super) fn create_dib_pattern_brush_pt(win: &mut Windows, env: &mut Env<'_>, at: At, [packed, usage]: [u32; 2]) -> Result<Reply, End> {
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
        (header_word(&header, 8) & 0xffff, low_u16(header_word(&header, 10) & 0xffff), BI_RGB, header_word(&header, 4) & 0xffff, header_word(&header, 6) & 0xffff)
    } else {
        let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
        (u32::from(u16::from_le_bytes([planes_low, planes_high])), u16::from_le_bytes([bits_low, bits_high]), header_word(&header, 16), header_word(&header, 4), header_word(&header, 8))
    };
    if planes != 1 {
        return Err(unsupported(API, "planes が 1 でない"));
    }
    // 実機: 1・4・8・16・24・32 以外のビット数は無音で 0 (membad プローブの brushbit.bit2/bit3/bit5 — last error は変わらない)。
    let Some(depth) = Depth::from_bits(bits) else { return Ok(Reply::Return(0)) };
    if compression != BI_RGB {
        return Err(unsupported(API, "BI_RGB 以外の圧縮"));
    }
    let width = width.cast_signed();
    let height = height.cast_signed();
    let layout = Layout::new(width, height, depth).ok_or(unsupported(API, "幅が正でないか高さが 0 か大きすぎる DIB"))?;
    let entry = if core { 3 } else { 4 };
    let pal = usage != DIB_RGB_COLORS && matches!(depth, Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8);
    // 実機: 番号の形式では色表は u16 の番号の並びで、画素の並びはその分だけ手前にある
    // (membad プローブの cdibpal — ブラシは作れて、色は塗るときに描く先の DC のパレットで解決される)。
    let stride = if pal { 2 } else { entry };
    let (colors, table_len) = match depth {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
            let used = if core { 0 } else { header_word(&header, 32) };
            let cap = 1u32 << depth.bits();
            let count = if used == 0 { cap } else { used };
            let table = packed.wrapping_add(header_word(&header, 0));
            let bytes = match crate::win::api::read_vec(win, env, at, table, host_len(count.saturating_mul(stride)))? {
                Ok(bytes) => bytes,
                Err(reply) => return Ok(reply),
            };
            let colors = if pal {
                bytes.as_chunks::<2>().0.iter().map(|pair| Quad::from_bytes([pair[0], pair[1], 0, 0])).collect::<Vec<Quad>>()
            } else if core {
                bytes.as_chunks::<3>().0.iter().map(|triple| Quad::from_bytes([triple[0], triple[1], triple[2], 0])).collect::<Vec<Quad>>()
            } else {
                bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect::<Vec<Quad>>()
            };
            (colors, count)
        }
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => (Vec::new(), 0),
    };
    let bits_addr = packed.checked_add(header_word(&header, 0)).and_then(|addr| addr.checked_add(table_len.saturating_mul(stride))).ok_or(unsupported(API, "読めない画素"))?;
    let bits = read_guest(win, env, bits_addr, host_len(layout.bytes()))?.ok_or(unsupported(API, "読めない画素"))?;
    let count = layout.width().checked_mul(layout.height()).and_then(|cells| usize::try_from(cells).ok()).ok_or(unsupported(API, "大きすぎるビットマップ"))?;
    let mut cells = Vec::with_capacity(count);
    let mut alpha = Vec::with_capacity(count);
    if !pal {
        for index in 0..count {
            cells.push(pattern_color(&bits, layout, &colors, index).ok_or(state("画素の並び"))?);
            if depth == Depth::Rgb32 {
                alpha.push(pattern_alpha(&bits, layout, index));
            }
        }
    }
    let pattern = if pal {
        // 番号の形式: 画素の値で色表 (番号の並び) を引いた、画素ごとのパレットの番号を覚える。
        // 色への解決は塗るとき — 描く先の DC のパレットの項目数の剰余で引く (cdibpaldc)。
        let table: Vec<u16> = colors.iter().map(|quad| u16::from_le_bytes([quad.blue, quad.green])).collect();
        let mut indexed = Vec::with_capacity(count);
        for index in 0..count {
            let pixel = pattern_raw(&bits, layout, index).ok_or(state("画素の並び"))?;
            indexed.push(table.get(crate::guest::host_len(pixel)).copied().unwrap_or(0));
        }
        Brush::DibPalette { width: layout.width(), height: layout.height(), indices: indexed.into() }
    } else {
        Brush::Dib { width: layout.width(), height: layout.height(), cells: cells.into(), alpha: alpha.into() }
    };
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
