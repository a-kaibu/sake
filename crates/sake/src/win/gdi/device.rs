//! 画面と同じ形式の関数: CreateCompatibleBitmap・GetDIBits・GetDeviceGammaRamp・GetDeviceCaps。
//!
//! 画面は 32 ビットの色 (guest/screen.golden の Windows 実機)。SDL 1.2 の DIB_SussScreenDepth は
//! 画面の DC と互換の 1x1 のビットマップを作り、画素を読まない GetDIBits を二度呼んで画面の形を知る
//! (一度目はビット数 0 で見出しを、二度目はその見出しで色の欄を書かせる)。

mod dibits;

use kome::Resource;

use super::api::{BI_BITFIELDS, BI_RGB, DIB_RGB_COLORS, HEADER_LEN, header_word, read_guest, write_guest};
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

/// # 契約
/// - 前: なし
/// - 後: 白黒の行を 16 ビットにそろえたバイト数。あふれは飽和
fn mono_stride(width: u32) -> u32 {
    (width.saturating_add(15) / 16).saturating_mul(2)
}

/// 装置のビットマップの BITMAP の 6 個の語 (型 0、幅、高さ、2 バイトへ揃えた行の幅、planes 1 と
/// ビット数、画素の場所 NULL)。
///
/// # 契約
/// - 前: なし
/// - 後: BITMAP の語の並び (32 ビットは行の幅が幅の 4 倍、白黒は幅を 16 ビットへ揃えたバイト数。あふれは飽和) @test(sake::devbitmap devbitmap::the_default_host_matches_windows)
pub(super) fn object(bitmap: &Device) -> [u32; 6] {
    let (bits, row) = match bitmap.format {
        Format::Screen => (SCREEN_BITS, bitmap.width.saturating_mul(4)),
        Format::Mono => (1, mono_stride(bitmap.width)),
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
    let pixels = vec![BLACK; usize::try_from(count).unwrap_or(0)];
    let mut device = Device { width, height, format: Format::Mono, pixels };
    if data != 0 {
        let total = mono_stride(width).saturating_mul(height);
        let mut bytes = Vec::new();
        for i in 0..total {
            let Some(byte) = read_guest(win, env, data.checked_add(i).ok_or(state("画素のメモリ"))?, 1)? else { return Err(unsupported(API, "画素を読めない")) };
            bytes.push(byte.first().copied().unwrap_or(0));
        }
        apply_mono_bits(&mut device, &bytes);
    }
    insert_device(win, device)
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
        // 実機は DC でないハンドルをエラーを変えずに 0 とする (membad プローブの createcompatbmp.brush)。
        None => return Ok(Reply::Return(0)),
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
            // 実機: 番号は下位の語だけで、上位の語は無視する (membad プローブの pal.cidxbig)。
            // 標準のパレットの外の番号は黒になる (membad プローブの pal.cidx255/cidx300)。
            let Some(entry) = DEFAULT_ENTRIES.get(usize::from(u16::from_le_bytes([red, green]))) else {
                return Ok(BLACK);
            };
            let [red, green, blue, _] = entry.to_le_bytes();
            Ok(Rgb { red, green, blue })
        }
        (Format::Mono, COLORREF | PALETTERGB | PALETTEINDEX) => {
            // 実機: 赤・緑・青の平均の明るさが 0x80 以上なら白、他は黒 — 灰色でなくてもよい
            // (membad プローブの pal.mgreen/myellow/mgray7f/mgray80 — 緑だけは黒、黄は白)。
            let color = Rgb::resolve_colorref(value).ok_or(state("確かめた形式の色"))?;
            let brightness = (u32::from(color.red) + u32::from(color.green) + u32::from(color.blue)) / 3;
            Ok(if brightness >= u32::from(MONO_WHITE) { WHITE } else { BLACK })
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
/// - 拒む: DC でない、画素を読むときに DIB セクション以外か dibits::copy が拒む形、照会時に画面形式の装置のビットマップ以外・0 以外の始めの行・DIB_PAL_COLORS・不正な BITMAPINFO なら End
/// - 後: 画素を読むときは指定の形式へ走査線を写し、行数を返す。照会時はビット数が 0 なら見出し (幅、高さ、planes 1、32 ビット、BI_BITFIELDS、画素の長さ、他は 0) を書き、32 ビットの BI_BITFIELDS なら見出しに続く赤・緑・青のマスクを書く。最後のエラーは変えず、求めた行の数をビットマップの高さまでに切って返す
/// - 変える: env, win
/// - 失敗: 変えうる env — 見出しを読むために借りる。書く途中で止まる
fn get_di_bits(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, bitmap, start, lines, bits, info, usage]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "GetDIBits";
    if dc == 0 || bitmap == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの getdib.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    if bits != 0 {
        // 実機はビットマップの検査より先に見出しを読む — 読めない見出しは自然な例外 (membad プローブの getdib.info_null/edge)、
        // 見出しの大きさが 40/108/124 でなければエラーを変えずに 0 (membad プローブの getdib.info_ro)。
        let header = match crate::win::api::read_vec(win, env, at, info, HEADER_LEN)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
        if !matches!(header_word(&header, 0), 40 | 108 | 124) {
            return Ok(Reply::Return(0));
        }
        // 画素の転送: DIB セクションからの読み出し (実機で測った規則)。
        let Some(Bitmap::Dib(dib)) = win.gdi.bitmap(Hgdi(bitmap)) else {
            return Err(unsupported(API, "画素を読むのは DIB セクション以外"));
        };
        return dibits::copy(win, env, at, dib, dibits::Direction::Read, [start, lines, bits, info, usage]);
    }
    // 実機: 照会形は白黒 (1 ビット) の装置のビットマップも受け付ける (membad プローブの getdibq.mono)。
    let Some(Bitmap::Device(Device { width, height, format, .. })) = win.gdi.bitmap(Hgdi(bitmap)) else {
        return Err(unsupported(API, "装置のビットマップ以外"));
    };
    let (width, height, format) = (*width, *height, *format);
    if start != 0 {
        return Err(unsupported(API, "0 以外の始めの行"));
    }
    // 実機: 照会形は DIB_PAL_COLORS でも V4 (108) の見出しでも成功する (membad プローブの getdibq.palcolors/v4)。
    // 画素の翻訳が要らないので色表の形式は結果に関わらない。
    let _ = usage;
    let header = match crate::win::api::read_vec(win, env, at, info, HEADER_LEN)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
    // 実機: 大きさは 40 以上なら読む — 小さすぎる見出しは無音の失敗 (membad プローブの setdib.size*)。last error は変わらない。
    if !(40..=248).contains(&header_word(&header, 0)) {
        return Ok(Reply::Return(0));
    }
    let count = header_word(&header, 12) >> 16;
    // 実機が書く内容 (membad プローブの getdibq.mono_content/scr_content):
    // 白黒はビット数 1・BI_RGB・画素の長さは行の詰め物込み・色表の数 2。画面の形式は 32 ビットの BI_BITFIELDS。
    let mono_stride = |width: u32, height: u32| width.saturating_add(31) / 32 * 4 * height;
    let (at, words) = match (count, header_word(&header, 16), format) {
        (0, _, Format::Mono) => (info, vec![40, width, height, 1 << 16 | 1, BI_RGB, mono_stride(width, height), 0, 0, 2, 0]),
        (0, _, Format::Screen) => {
            let image = width.saturating_mul(4).saturating_mul(height);
            (info, vec![40, width, height, SCREEN_BITS << 16 | 1, BI_BITFIELDS, image, 0, 0, 0, 0])
        }
        (SCREEN_BITS, BI_BITFIELDS, _) => (info.wrapping_add(40), MASKS.to_vec()),
        _ => return Err(unsupported(API, "ビット数が 0 か 32 の BI_BITFIELDS 以外の形")),
    };
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    if !write_guest(win, env, at, &bytes)? {
        return Err(unsupported(API, "書けない BITMAPINFO"));
    }
    // 実機: 照会形の戻り値は 1 (membad プローブの getdibq.mono/rgb — 求めた行が 0 でも 1)。
    Ok(Reply::Return(1))
}

/// gdi32 の SetDIBits: バッファの画素を DIB セクションに写す。DC は色表の翻訳にしか要らず、
/// 32 ビット同士なら NULL でも写せる (実機で測った規則)。
///
/// # 契約
/// - 前: なし
/// - 拒む: DC でないハンドル (NULL は除く)、DIB セクションでないビットマップ、`dibits::copy` の拒むものは `End`
/// - 後: 走査線を写して写した行の数を返す。ビットマップが NULL なら 0
/// - 変える: env, win
/// - 失敗: 変えうる env, win — `dibits::copy` に従う
fn set_di_bits(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, bitmap, start, lines, bits, info, usage]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "SetDIBits";
    if bitmap == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は DC を検証しない — brush を渡しても写して行数を返す (membad プローブの setdib.brush)。
    // dc は色表の写像にだけ使う引数で、型の検査は無い。
    // 実機は BITMAPINFO の見出しをビットマップの検査より先に読む — 読めなければ access violation
    // (membad プローブの setdib.info_null/info_wild/info_edge は DIB セクションでないビットマップでも AV)。
    if let Err(reply) = crate::win::api::read_vec(win, env, at, info, 40)? {
        return Ok(reply);
    }
    let Some(Bitmap::Dib(dib)) = win.gdi.bitmap(Hgdi(bitmap)) else {
        return Err(unsupported(API, "DIB セクション以外"));
    };
    dibits::copy(win, env, at, dib, dibits::Direction::Write, [start, lines, bits, info, usage])
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でないなら `End`
/// - 後: NULL の出力は ERROR_INVALID_PARAMETER で FALSE、書けない出力は access violation。他は赤・緑・青の各 256 段の恒等の表 (段 i は i * 257) を書き、最後のエラーを 0 にして TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_device_gamma_ramp(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, ramp]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetDeviceGammaRamp";
    // 実機は DC でないハンドルを ERROR_MOD_NOT_FOUND で 0 とする (membad プローブの gamma.brush — ドライバ経路の検査の癖)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::MOD_NOT_FOUND, 0);
    }
    // 実機は NULL の出力を検証し、書けない出力は access violation (membad プローブの gamma.out_null/out_ro)。
    if ramp == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let bytes: Vec<u8> = (0..RAMP_STEPS).flat_map(|step| u16::try_from((step % 256).saturating_mul(257)).unwrap_or(u16::MAX).to_le_bytes()).collect();
    if let Err(reply) = crate::win::api::write_guest(win, env, at, ramp, &bytes)? {
        return Ok(reply);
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
    // 選んだビットマップは値を変えない (guest/dibcaps.golden)。DC の有無だけを調べる。
    let object = win.gdi.get(Hgdi(dc));
    if object.is_some() && !matches!(object, Some(Object::Dc(_))) {
        return Err(unsupported(API, "DC でない GDI のオブジェクト"));
    }
    if object.is_none() {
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
    let row_bytes = mono_stride(device.width);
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
    // 実機は NULL の出力先にビットマップの総バイト数を返す (membad プローブの bmpbits.out_null)。
    let want = if bits == 0 || count.cast_signed() < 0 { total } else { usize::try_from(count).unwrap_or(usize::MAX).min(total) };
    // 実機は書けない出力先をエラーを変えずに 0 で返す (membad プローブの bmpbits.out_ro)。
    if bits != 0 && want > 0 && !write_guest(win, env, bits, bytes.get(..want).unwrap_or(&[]))? {
        return Ok(Reply::Return(0));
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
    let total = usize::try_from(mono_stride(device.width).saturating_mul(device.height)).unwrap_or(0);
    let want = usize::try_from(count).unwrap_or(usize::MAX).min(total);
    let mut bytes = Vec::new();
    for i in 0..want {
        let Some(byte) = read_guest(win, env, bits.checked_add(u32::try_from(i).unwrap_or(0)).ok_or(state("ビット列のメモリ"))?, 1)? else { return Err(unsupported(API, "読めないビット列")) };
        bytes.push(byte.first().copied().unwrap_or(0));
    }
    let Some(device) = win.gdi.device_mut(Hgdi(bitmap)) else {
        return Err(state("ビットマップの参照"));
    };
    apply_mono_bits(device, &bytes);
    Ok(Reply::Return(u32::try_from(want).unwrap_or(0)))
}

/// # 契約
/// - 前: device は白黒の装置のビットマップ
/// - 後: 行を 16 ビットにそろえ、上位ビットから 1 を白、0 を黒として展開する。足りないバイトに対応する画素は変えない
/// - 変える: device
fn apply_mono_bits(device: &mut Device, bytes: &[u8]) {
    let row_bytes = mono_stride(device.width);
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
}
