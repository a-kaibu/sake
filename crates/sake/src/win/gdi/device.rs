//! 画面と同じ形式の関数: CreateCompatibleBitmap・GetDIBits・GetDeviceGammaRamp・GetDeviceCaps。
//!
//! 画面は 32 ビットの色 (guest/screen.golden の Windows 実機)。SDL 1.2 の DIB_SussScreenDepth は
//! 画面の DC と互換の 1x1 のビットマップを作り、画素を読まない GetDIBits を二度呼んで画面の形を知る
//! (一度目はビット数 0 で見出しを、二度目はその見出しで色の欄を書かせる)。

use kome::Resource;

use super::api::{DIB_RGB_COLORS, HEADER_LEN, header_word, read_guest, write_guest};
use super::palette::DEFAULT_ENTRIES;
use super::surface::Rgb;
use super::{Bitmap, Device, Format, Hgdi, Object, Surface};
use crate::end::End;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::state;
use crate::win::{Env, Reply, Windows};

/// 画面と同じ形式の関数。
pub static APIS: [Api; 8] = [
    api!("gdi32", "CreateBitmap", create_bitmap, 5),
    api!("gdi32", "CreateCompatibleBitmap", create_compatible_bitmap, 3),
    api!("gdi32", "GetDIBits", get_di_bits, 7),
    api!("gdi32", "SetDIBits", set_di_bits, 7),
    api!("gdi32", "GetBitmapBits", get_bitmap_bits, 3),
    api!("gdi32", "SetBitmapBits", set_bitmap_bits, 3),
    api!("gdi32", "GetDeviceGammaRamp", get_device_gamma_ramp, 2),
    api!("gdi32", "GetDeviceCaps", get_device_caps, 2),
];

include!(concat!(env!("OUT_DIR"), "/devcaps_table.rs"));

/// 画面のビット数。
const SCREEN_BITS: u32 = 32;
/// BI_BITFIELDS。
const BI_BITFIELDS: u32 = 3;
/// 32 ビットの画面の赤・緑・青のマスク。
const MASKS: [u32; 3] = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF];
/// COLORREF・PALETTEINDEX・PALETTERGB の上位のバイト。
const COLORREF: u8 = 0;
const PALETTEINDEX: u8 = 1;
const PALETTERGB: u8 = 2;
/// 白黒のビットマップで白になる灰色の明るさの下限 (guest/devbitmap.golden の mono.gray と mono.dark)。
const MONO_WHITE: u8 = 0x80;
/// 黒。
pub(super) const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
/// 白。
pub(super) const WHITE: Rgb = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
/// ガンマの表の段の数 (赤・緑・青の各 256)。
const RAMP_STEPS: u32 = 3 * 256;

/// 装置のビットマップの BITMAP の 6 個の語 (型 0、幅、高さ、2 バイトへ揃えた行の幅、planes 1 と
/// ビット数、画素の場所 NULL)。
///
/// # 契約
/// - 前: なし
/// - 後: BITMAP の語の並び (32 ビットは行の幅が幅の 4 倍、白黒は幅を 16 ビットへ揃えたバイト数。あふれは飽和) @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
pub(super) fn object(bitmap: &Device) -> [u32; 6] {
    let (bits, row) = match bitmap.format {
        Format::Screen => (SCREEN_BITS, bitmap.width.saturating_mul(4)),
        Format::Mono => (1, (bitmap.width.saturating_add(15) / 16).saturating_mul(2)),
    };
    [0, bitmap.width, bitmap.height, row, bits << 16 | 1, 0]
}

/// 装置のビットマップの画素の数の上限 (4096 × 4096)。
const MAX_PIXELS: u32 = 1 << 24;

/// 装置のビットマップを登録してハンドルを返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: ハンドルの返り値
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn insert_device(win: &mut Windows, bitmap: Device) -> Result<Reply, End> {
    let handle = win.gdi.insert(Object::Bitmap(Bitmap::Device(bitmap), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: `data` が 0 でなければ、白黒なら行を 16 ビットへ揃えたビットの並び (MSB 先) がゲストのメモリにある
/// - 拒む: 大きさが正でない、画素が多すぎる、planes・ビット数が白黒 (1, 1) でない、読めなければ `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 白黒の装置のビットマップを作りハンドルを返す。ビット 1 は白、0 は黒。`data` が 0 なら全部黒
/// - 変える: env, win
/// - 失敗: 変えうる env, win
fn create_bitmap(win: &mut Windows, env: &mut Env<'_>, _: At, [width, height, planes, bits, data]: [u32; 5]) -> Result<Reply, End> {
    const API: &str = "CreateBitmap";
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 {
        return Err(unsupported(API, "正でない大きさ"));
    }
    if planes != 1 || bits != 1 {
        return Err(unsupported(API, "白黒でないビットマップ"));
    }
    let count = width.saturating_mul(height);
    if count > MAX_PIXELS {
        return Err(unsupported(API, "画素が多すぎる大きさ"));
    }
    let mut pixels = vec![BLACK; usize::try_from(count).unwrap_or(0)];
    if data != 0 {
        // 行は 16 ビットへ揃えたバイト数、ビットは MSB 先。1 は白。
        let row_bytes = width.saturating_add(15).saturating_div(16).saturating_mul(2);
        let total = row_bytes.saturating_mul(height);
        let mut bytes = Vec::new();
        for i in 0..total {
            let Some(byte) = read_guest(win, env, data.checked_add(i).ok_or(state("画素のメモリ"))?, 1)? else { return Err(unsupported(API, "画素を読めない")) };
            bytes.push(byte.first().copied().unwrap_or(0));
        }
        for y in 0..height {
            for x in 0..width {
                let byte = usize::try_from(y.saturating_mul(row_bytes).saturating_add(x / 8)).map_err(|_| state("画素の位置"))?;
                let bit = 7u32.checked_sub(x % 8).ok_or(state("画素の位置"))?;
                if bytes.get(byte).is_some_and(|byte| byte >> bit & 1 == 1) {
                    let index = usize::try_from(y.saturating_mul(width).saturating_add(x)).map_err(|_| state("画素の位置"))?;
                    if let Some(pixel) = pixels.get_mut(index) {
                        *pixel = WHITE;
                    }
                }
            }
        }
    }
    insert_device(win, Device { width, height, format: Format::Mono, pixels })
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、既定でないビットマップを選んだメモリ DC、大きさが正でない、画素が多すぎれば `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 画面かウィンドウの DC なら画面と同じ 32 ビット、既定のビットマップを選んだメモリ DC なら白黒の、全ての画素が黒の装置のビットマップを作り、ハンドルを返す。最後のエラーは変えない @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_compatible_bitmap(win: &mut Windows, _: &mut Env<'_>, _: At, [dc, cx, cy]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "CreateCompatibleBitmap";
    let default = win.gdi.default_bitmap();
    let format = match win.gdi.dc_ref(Hgdi(dc)).map(|dc| dc.surface) {
        Some(Surface::Screen | Surface::Window(_)) => Format::Screen,
        Some(Surface::Bitmap(bitmap)) if bitmap == default => Format::Mono,
        Some(Surface::Bitmap(_)) => return Err(unsupported(API, "既定でないビットマップを選んだメモリ DC と互換のビットマップ")),
        None => return Err(unsupported(API, "DC でないハンドル")),
    };
    if cx.cast_signed() <= 0 || cy.cast_signed() <= 0 {
        return Err(unsupported(API, "正でない大きさ"));
    }
    let count = cx.saturating_mul(cy);
    if count > MAX_PIXELS {
        return Err(unsupported(API, "画素が多すぎる大きさ"));
    }
    let pixels = vec![BLACK; usize::try_from(count).unwrap_or(0)];
    insert_device(win, Device { width: cx, height: cy, format, pixels })
}

/// SetPixel の色 `value` を、形式 `format` の装置のビットマップの画素の色にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 32 ビットで、標準のパレットの外か上位の語が 0 でない PALETTEINDEX、COLORREF・PALETTEINDEX・PALETTERGB でない値。白黒で、灰色でない色か COLORREF でない値は `Unsupported`
/// - 後: 32 ビットは COLORREF と PALETTERGB の赤・緑・青そのまま、PALETTEINDEX は標準のパレットのその項目の色。白黒は灰色の明るさが 0x80 以上なら白、他は黒 @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
pub(super) fn rounded(api: &'static str, format: Format, value: u32) -> Result<Rgb, End> {
    let [red, green, blue, kind] = value.to_le_bytes();
    match (format, kind) {
        (Format::Screen, COLORREF | PALETTERGB) => Ok(Rgb { red, green, blue }),
        (Format::Screen, PALETTEINDEX) => {
            if blue != 0 {
                return Err(unsupported(api, "上位の語が 0 でない PALETTEINDEX"));
            }
            let entry = DEFAULT_ENTRIES.get(usize::from(u16::from_le_bytes([red, green]))).ok_or(unsupported(api, "標準のパレットの外の PALETTEINDEX"))?;
            let [red, green, blue, _] = entry.to_le_bytes();
            Ok(Rgb { red, green, blue })
        }
        (Format::Mono, COLORREF) => {
            if red != green || green != blue {
                return Err(unsupported(api, "白黒のビットマップへの灰色でない色"));
            }
            Ok(if red >= MONO_WHITE { WHITE } else { BLACK })
        }
        (Format::Screen, _) | (Format::Mono, _) => Err(unsupported(api, "COLORREF・PALETTEINDEX・PALETTERGB でない色")),
    }
}

/// 白黒のビットマップへ塗るブラシの色の網かけ (装置の座標の x + y が偶数の画素と奇数の画素の色)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 灰色でない色と、黒・白・0x7F7F7F・0x808080 でない灰色は `Unsupported`
/// - 後: 黒と白はその色の一色。0x7F7F7F と 0x808080 は偶数が白、奇数が黒の市松 (guest/devbitmap.golden の mono.blt.gray・mono.blt.dark) @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
pub(super) fn mono_brush(api: &'static str, color: Rgb) -> Result<[Rgb; 2], End> {
    if color.red != color.green || color.green != color.blue {
        return Err(unsupported(api, "白黒のビットマップへの灰色でないブラシ"));
    }
    match color.red {
        0 => Ok([BLACK, BLACK]),
        0xFF => Ok([WHITE, WHITE]),
        MONO_CHECKER_DARK | MONO_CHECKER_LIGHT => Ok([WHITE, BLACK]),
        _ => Err(unsupported(api, "白黒のビットマップへの測っていない灰色のブラシ")),
    }
}

/// 白黒のビットマップへ市松の網かけで塗る、測った灰色のブラシの明るさ。
const MONO_CHECKER_DARK: u8 = 0x7F;
const MONO_CHECKER_LIGHT: u8 = 0x80;

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、装置のビットマップでない、画素を読む (lpvBits が NULL でない)、0 以外の始めの行、DIB_PAL_COLORS、読めないか書けない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、ビット数が 0 か 32 の BI_BITFIELDS でなければ `End`
/// - 後: ビット数が 0 なら見出し (幅、高さ、planes 1、32 ビット、BI_BITFIELDS、画素の長さ、他は 0) を書き、32 ビットの BI_BITFIELDS なら見出しに続く赤・緑・青のマスクを書く。最後のエラーは変えず、求めた行の数をビットマップの高さまでに切って返す
/// - 変える: env, win
/// - 失敗: 変えうる env — 見出しを読むために借りる。書く途中で止まる
fn get_di_bits(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, bitmap, start, lines, bits, info, usage]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "GetDIBits";
    if dc == 0 || bitmap == 0 {
        return Ok(Reply::Return(0));
    }
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return Err(unsupported(API, "DC でないハンドル"));
    }
    if bits != 0 {
        // 画素の転送: DIB セクションの同じ形式への読み出し (実機で測った規則)。
        let Some(super::Bitmap::Dib(dib)) = win.gdi.bitmap(Hgdi(bitmap)) else {
            return Err(unsupported(API, "画素を読むのは DIB セクション以外"));
        };
        let dib = dib.clone();
        let job = CopyJob { api: API, dib: &dib, start, lines, bits, info, usage, direction: Direction::Read, life: core::marker::PhantomData };
        return copy_lines(win, env, &job);
    }
    let Some(Bitmap::Device(Device { width, height, format: Format::Screen, .. })) = win.gdi.bitmap(Hgdi(bitmap)) else {
        return Err(unsupported(API, "画面と同じ形式の装置のビットマップ以外"));
    };
    let (width, height) = (*width, *height);
    if start != 0 {
        return Err(unsupported(API, "0 以外の始めの行"));
    }
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(API, "DIB_PAL_COLORS"));
    }
    let header = read_guest(win, env, info, HEADER_LEN)?.ok_or(unsupported(API, "読めない BITMAPINFO"))?;
    if usize::try_from(header_word(&header, 0)) != Ok(HEADER_LEN) {
        return Err(unsupported(API, "BITMAPINFOHEADER 以外の見出し"));
    }
    let count = header_word(&header, 12) >> 16;
    let (at, words) = match (count, header_word(&header, 16)) {
        (0, _) => {
            let image = width.saturating_mul(4).saturating_mul(height);
            (info, vec![40, width, height, SCREEN_BITS << 16 | 1, BI_BITFIELDS, image, 0, 0, 0, 0])
        }
        (SCREEN_BITS, BI_BITFIELDS) => (info.wrapping_add(40), MASKS.to_vec()),
        _ => return Err(unsupported(API, "ビット数が 0 か 32 の BI_BITFIELDS 以外の形")),
    };
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    if !write_guest(win, env, at, &bytes)? {
        return Err(unsupported(API, "書けない BITMAPINFO"));
    }
    Ok(Reply::Return(lines.min(height)))
}

/// 転送の向き。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    /// GetDIBits: ビットマップからバッファへ。
    Read,
    /// SetDIBits: バッファからビットマップへ。
    Write,
}

/// 行走用の転送の注文。
struct CopyJob<'a, 'b> {
    /// 関数名 (エラーのため)。
    api: &'static str,
    /// 写す DIB セクション。
    dib: &'a super::Dib,
    /// 始めの走査線。
    start: u32,
    /// 行数。
    lines: u32,
    /// バッファ。
    bits: u32,
    /// 見出し。
    info: u32,
    /// 色表の使い方。
    usage: u32,
    /// 向き。
    direction: Direction,
    /// 借用の印。
    life: core::marker::PhantomData<&'b ()>,
}

/// DIB セクションとバッファの間で行走用を写す。両方とも 32 ビットの BI_RGB (実機で測った規則)。
///
/// 走査線は画像の下から数える。始めの行と行数は走査線の番号で、写す行は詰めて並ぶ:
/// 下向きの並び (高さが正) ならメモリの行 j は走査線 start+j、上向き (負) なら写す範囲の上から
/// j 番目で走査線 start+(行数-1-j)。戻り値は写した行の数 (高さまでに切る)。
///
/// # 契約
/// - 前: `dib` は 32 ビットの DIB セクション
/// - 拒む: 読めないか書けない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、幅かビット数か圧縮が違う形、DIB_PAL_COLORS、読めないか書けない画素のメモリは `End`
/// - 後: 行走用を写して写した行の数を返す
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 見出しか画素を読むために借りる。書く途中で止まる
fn copy_lines(win: &mut Windows, env: &mut Env<'_>, job: &CopyJob<'_, '_>) -> Result<Reply, End> {
    let CopyJob { api, dib, start, lines, bits, info, usage, direction, life: _ } = *job;
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(api, "DIB_PAL_COLORS"));
    }
    let header = read_guest(win, env, info, HEADER_LEN)?.ok_or(unsupported(api, "読めない BITMAPINFO"))?;
    if usize::try_from(header_word(&header, 0)) != Ok(HEADER_LEN) {
        return Err(unsupported(api, "BITMAPINFOHEADER 以外の見出し"));
    }
    let width = header_word(&header, 4);
    let height = header_word(&header, 8).cast_signed();
    let depth = header_word(&header, 12) >> 16;
    let compression = header_word(&header, 16);
    if width != dib.layout.width() || depth != 32 || compression != 0 {
        return Err(unsupported(api, "幅かビット数か圧縮が違う形"));
    }
    if height == 0 {
        return Err(unsupported(api, "高さが 0 の形"));
    }
    let layout_height = dib.layout.height();
    let count = lines.min(layout_height.saturating_sub(start));
    let row = width.checked_mul(4).ok_or(state("行の長さ"))?;
    let top_down = height < 0;
    let mut copied = 0u32;
    for j in 0..count {
        let scanline = start.checked_add(j).ok_or(state("走査線"))?;
        // 走査線は画像の下から数える: メモリの行は下向きならそのまま、上向きなら裏返す。
        let source_memory = if dib.layout.top_down() { layout_height.checked_sub(scanline.checked_add(1).ok_or(state("走査線"))?).ok_or(state("走査線"))? } else { scanline };
        // バッファのメモリの行: 下向きなら詰めて j、上向きなら写す範囲の上から j 番目 (走査線 start+(count-1-j))。
        let buffer_memory = if top_down { count.checked_sub(j.checked_add(1).ok_or(state("行"))?).ok_or(state("行"))? } else { j };
        // 読む側と書く側のメモリの行を向きに合わせる。
        let (src, dst) = match direction {
            Direction::Read => (source_memory, buffer_memory),
            Direction::Write => (buffer_memory, source_memory),
        };
        let src_addr = match direction {
            Direction::Read => dib.bits.get().checked_add(src.checked_mul(row).ok_or(state("画素の場所"))?).ok_or(state("画素の場所"))?,
            Direction::Write => bits.checked_add(src.checked_mul(row).ok_or(state("画素の場所"))?).ok_or(state("画素の場所"))?,
        };
        let dst_addr = match direction {
            Direction::Read => bits.checked_add(dst.checked_mul(row).ok_or(state("画素の場所"))?).ok_or(state("画素の場所"))?,
            Direction::Write => dib.bits.get().checked_add(dst.checked_mul(row).ok_or(state("画素の場所"))?).ok_or(state("画素の場所"))?,
        };
        let bytes = read_guest(win, env, src_addr, usize::try_from(row).map_err(|_| state("行の長さ"))?)?.ok_or(unsupported(api, "読めない画素のメモリ"))?;
        if !write_guest(win, env, dst_addr, &bytes)? {
            return Err(unsupported(api, "書けない画素のメモリ"));
        }
        copied = copied.checked_add(1).ok_or(state("行"))?;
    }
    Ok(Reply::Return(copied))
}

/// gdi32 の SetDIBits: バッファの画素を DIB セクションに写す。DC は色表の翻訳にしか要らず、
/// 32 ビット同士なら NULL でも写せる (実機で測った規則)。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドル (NULL は除く)、DIB セクションでないビットマップ、`copy_lines` の拒むものは `End`
/// - 後: 行走用を写して写した行の数を返す。ビットマップが NULL なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — `copy_lines` に従う
fn set_di_bits(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, bitmap, start, lines, bits, info, usage]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "SetDIBits";
    if bitmap == 0 {
        return Ok(Reply::Return(0));
    }
    if dc != 0 && win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return Err(unsupported(API, "DC でないハンドル"));
    }
    let Some(super::Bitmap::Dib(dib)) = win.gdi.bitmap(Hgdi(bitmap)) else {
        return Err(unsupported(API, "DIB セクション以外"));
    };
    let dib = dib.clone();
    let job = CopyJob { api: API, dib: &dib, start, lines, bits, info, usage, direction: Direction::Write, life: core::marker::PhantomData };
    copy_lines(win, env, &job)
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、書けない出力先なら `End`
/// - 後: 赤・緑・青の各 256 段の恒等の表 (段 i は i * 257) を書き、最後のエラーを 0 にして TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_device_gamma_ramp(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, ramp]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetDeviceGammaRamp";
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return Err(unsupported(API, "DC でないハンドル"));
    }
    let bytes: Vec<u8> = (0..RAMP_STEPS).flat_map(|step| u16::try_from((step % 256).saturating_mul(257)).unwrap_or(u16::MAX).to_le_bytes()).collect();
    if !write_guest(win, env, ramp, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない GDI のオブジェクト、測った範囲の外の番号は `End`
/// - 後: 画面・ウィンドウ・メモリ DC (選んだビットマップによらない) は、番号 0x00-0x7F なら測った値 (HORZRES 1024、VERTRES 768、BITSPIXEL 32、LOGPIXELSX・LOGPIXELSY 96、VREFRESH 64 など)、他の番号は 0 を返し、最後のエラーを変えない。GDI のハンドルでも DC でもない値 (NULL を含む) は 0 と ERROR_INVALID_HANDLE @test(the_devcaps_scenario_translated_matches_windows) @test(sake::dibcaps dibcaps::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_device_caps(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, index]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetDeviceCaps";
    // 借りた DC の型紙の枝の中から抜けると Flux が止まるので (docs/flux.md)、先に写してから比べる。
    // 選んだビットマップは値を変えない (guest/dibcaps.golden)。
    let surface = win.gdi.dc(Hgdi(dc)).map(|dc| dc.surface);
    if surface.is_none() && (win.gdi.get(Hgdi(dc)).is_some() || win.gdi.is_stock(Hgdi(dc))) {
        return Err(unsupported(API, "DC でない GDI のオブジェクト"));
    }
    if surface.is_none() {
        return win.fail(env, at.thread, NOT_DC_ERROR, 0);
    }
    let index = index.cast_signed();
    if index < MEASURED_CAPS.0 || index > MEASURED_CAPS.1 {
        return Err(unsupported(API, "測った範囲の外の番号"));
    }
    let value = usize::try_from(index).ok().and_then(|index| DEVICE_CAPS.get(index)).copied().unwrap_or(0);
    Ok(Reply::Return(value.cast_unsigned()))
}

/// 白黒のビットマップのビット列: 行は 16 ビットへ揃えたバイト数、ビットは MSB 先で 1 は白。
///
/// # 契約
/// - 前: `pixels` は幅×高さの画素 @type(Device)
/// - 拒む: なし
/// - 後: ビット列 @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
fn mono_bits(device: &Device) -> Vec<u8> {
    let row_bytes = device.width.saturating_add(15).saturating_div(16).saturating_mul(2);
    let mut bytes = vec![0u8; usize::try_from(row_bytes.saturating_mul(device.height)).unwrap_or(0)];
    for y in 0..device.height {
        for x in 0..device.width {
            let index = usize::try_from(y.saturating_mul(device.width).saturating_add(x)).unwrap_or(0);
            let white = device.pixels.get(index).is_some_and(|p| *p == WHITE);
            if white {
                let at = usize::try_from(y.saturating_mul(row_bytes).saturating_add(x / 8)).unwrap_or(0);
                let bit = 7u32.saturating_sub(x % 8);
                if let Some(byte) = bytes.get_mut(at) {
                    *byte |= 1u8.checked_shl(bit).unwrap_or(0);
                }
            }
        }
    }
    bytes
}

/// GetBitmapBits: ビットマップのビット列を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: 白黒でないビットマップ、書けない出力先なら `End`
/// - 後: 写したバイト数 (ビットマップのバイト数と `count` の小さい方。負の `count` は全部)。NULL やビットマップでなければ 0。最後のエラーは変えない @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win
fn get_bitmap_bits(win: &mut Windows, env: &mut Env<'_>, _: At, [bitmap, count, bits]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetBitmapBits";
    let Some(Bitmap::Device(device)) = win.gdi.bitmap(Hgdi(bitmap)) else {
        return Ok(Reply::Return(0));
    };
    if device.format != Format::Mono {
        return Err(unsupported(API, "白黒でないビットマップ"));
    }
    let bytes = mono_bits(device);
    let total = bytes.len();
    let want = if count.cast_signed() < 0 { total } else { usize::try_from(count).unwrap_or(usize::MAX).min(total) };
    if bits != 0 && want > 0 && !write_guest(win, env, bits, bytes.get(..want).unwrap_or(&[]))? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(u32::try_from(want).unwrap_or(0)))
}

/// SetBitmapBits: ビットマップのビット列を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 白黒でないビットマップ、読めないビット列なら `End`
/// - 後: 使ったバイト数 (ビットマップのバイト数と `count` の小さい方)。NULL やビットマップでなければ 0。最後のエラーは変えない @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win
fn set_bitmap_bits(win: &mut Windows, env: &mut Env<'_>, _: At, [bitmap, count, bits]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SetBitmapBits";
    let Some(Bitmap::Device(device)) = win.gdi.bitmap(Hgdi(bitmap)) else {
        return Ok(Reply::Return(0));
    };
    if device.format != Format::Mono {
        return Err(unsupported(API, "白黒でないビットマップ"));
    }
    let row_bytes = device.width.saturating_add(15).saturating_div(16).saturating_mul(2);
    let total = usize::try_from(row_bytes.saturating_mul(device.height)).unwrap_or(0);
    let want = usize::try_from(count).unwrap_or(usize::MAX).min(total);
    let mut bytes = Vec::new();
    for i in 0..want {
        let Some(byte) = read_guest(win, env, bits.checked_add(u32::try_from(i).unwrap_or(0)).ok_or(state("ビット列のメモリ"))?, 1)? else { return Err(unsupported(API, "読めないビット列")) };
        bytes.push(byte.first().copied().unwrap_or(0));
    }
    let Some(device) = win.gdi.device_mut(Hgdi(bitmap)) else {
        return Err(state("ビットマップの参照"));
    };
    for y in 0..device.height {
        for x in 0..device.width {
            let at = usize::try_from(y.saturating_mul(row_bytes).saturating_add(x / 8)).unwrap_or(0);
            // 書かれなかったバイトの画素はそのまま。
            let Some(byte) = bytes.get(at) else { continue };
            let bit = 7u32.saturating_sub(x % 8);
            let white = byte.checked_shr(bit).unwrap_or(0) & 1 == 1;
            let index = usize::try_from(y.saturating_mul(device.width).saturating_add(x)).unwrap_or(0);
            if let Some(pixel) = device.pixels.get_mut(index) {
                *pixel = if white { WHITE } else { BLACK };
            }
        }
    }
    Ok(Reply::Return(u32::try_from(want).unwrap_or(0)))
}
