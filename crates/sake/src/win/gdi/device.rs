//! 画面と同じ形式の関数: CreateCompatibleBitmap・GetDIBits・GetDeviceGammaRamp・GetDeviceCaps。
//!
//! 画面は 32 ビットの色 (guest/screen.golden の Windows 実機)。SDL 1.2 の DIB_SussScreenDepth は
//! 画面の DC と互換の 1x1 のビットマップを作り、画素を読まない GetDIBits を二度呼んで画面の形を知る
//! (一度目はビット数 0 で見出しを、二度目はその見出しで色の欄を書かせる)。

use kome::Resource;

use super::api::{DIB_RGB_COLORS, HEADER_LEN, header_word, read_guest, write_guest};
use super::{Bitmap, Hgdi, Object, Surface};
use crate::end::End;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// 画面と同じ形式の関数。
pub static APIS: [Api; 4] = [
    api!("gdi32", "CreateCompatibleBitmap", create_compatible_bitmap, 3),
    api!("gdi32", "GetDIBits", get_di_bits, 7),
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
/// ガンマの表の段の数 (赤・緑・青の各 256)。
const RAMP_STEPS: u32 = 3 * 256;

/// 装置のビットマップの BITMAP の 6 個の語 (型 0、幅、高さ、2 バイトへ揃えた行の幅、planes 1 と
/// ビット数、画素の場所 NULL)。
///
/// # 契約
/// - 前: なし
/// - 後: BITMAP の語の並び (32 ビットなので行の幅は幅の 4 倍。あふれは飽和) @test(the_screen_scenario_translated_matches_windows)
pub(super) const fn object(width: u32, height: u32) -> [u32; 6] {
    [0, width, height, width.saturating_mul(4), SCREEN_BITS << 16 | 1, 0]
}

/// # 契約
/// - 前: なし
/// - 拒む: 画面かウィンドウの DC でない、大きさが正でなければ `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 画面と同じ 32 ビットの形式の装置のビットマップを作り、ハンドルを返す
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_compatible_bitmap(win: &mut Windows, _: &mut Env<'_>, _: At, [dc, cx, cy]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "CreateCompatibleBitmap";
    match win.gdi.dc(Hgdi(dc)).map(|dc| dc.surface) {
        Some(Surface::Screen | Surface::Window(_)) => {}
        Some(Surface::Bitmap(_)) => return Err(unsupported(API, "メモリ DC と互換のビットマップ")),
        None => return Err(unsupported(API, "DC でないハンドル")),
    }
    if cx.cast_signed() <= 0 || cy.cast_signed() <= 0 {
        return Err(unsupported(API, "正でない大きさ"));
    }
    let handle = win.gdi.insert(Object::Bitmap(Bitmap::Device { width: cx, height: cy }, None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、装置のビットマップでない、画素を読む (lpvBits が NULL でない)、0 以外の始めの行、DIB_PAL_COLORS、読めないか書けない BITMAPINFO、BITMAPINFOHEADER 以外の見出し、ビット数が 0 か 32 の BI_BITFIELDS でなければ `End`
/// - 後: ビット数が 0 なら見出し (幅、高さ、planes 1、32 ビット、BI_BITFIELDS、画素の長さ、他は 0) を書き、32 ビットの BI_BITFIELDS なら見出しに続く赤・緑・青のマスクを書く。最後のエラーは変えず、求めた行の数をビットマップの高さまでに切って返す
/// - 変える: env, win
/// - 失敗: 変えうる env — 見出しを読むために借りる。書く途中で止まる
fn get_di_bits(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, bitmap, start, lines, bits, info, usage]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "GetDIBits";
    if win.gdi.dc(Hgdi(dc)).is_none() {
        return Err(unsupported(API, "DC でないハンドル"));
    }
    let Some(&Bitmap::Device { width, height }) = win.gdi.bitmap(Hgdi(bitmap)) else {
        return Err(unsupported(API, "装置のビットマップ以外"));
    };
    if bits != 0 {
        return Err(unsupported(API, "画素の読み出し"));
    }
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

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、書けない出力先なら `End`
/// - 後: 赤・緑・青の各 256 段の恒等の表 (段 i は i * 257) を書き、最後のエラーを 0 にして TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_device_gamma_ramp(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, ramp]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetDeviceGammaRamp";
    if win.gdi.dc(Hgdi(dc)).is_none() {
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
/// - 拒む: DC でない GDI のオブジェクト、既定でないビットマップを選んだメモリ DC、測った範囲の外の番号は `End`
/// - 後: 画面・ウィンドウ・既定のビットマップのメモリ DC は、番号 0x00-0x7F なら測った値 (HORZRES 1024、VERTRES 768、BITSPIXEL 32、LOGPIXELSX・LOGPIXELSY 96、VREFRESH 64 など)、他の番号は 0 を返し、最後のエラーを変えない。GDI のハンドルでも DC でもない値 (NULL を含む) は 0 と ERROR_INVALID_HANDLE @test(the_devcaps_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_device_caps(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, index]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetDeviceCaps";
    // 借りた DC の型紙の枝の中から抜けると Flux が止まるので (docs/flux.md)、先に写してから比べる。
    let surface = win.gdi.dc(Hgdi(dc)).map(|dc| dc.surface);
    let default = win.gdi.default_bitmap();
    if let Some(Surface::Bitmap(bitmap)) = surface
        && bitmap != default
    {
        return Err(unsupported(API, "既定でないビットマップを選んだメモリ DC"));
    }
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
