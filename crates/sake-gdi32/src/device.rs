//! 画面と同じ形式の関数: GetDIBits・GetDeviceGammaRamp・GetDeviceCaps。
//!
//! 画面は 32 ビットの色 (guest/screen.golden の Windows 実機)。SDL 1.2 の DIB_SussScreenDepth は
//! 画面の DC と互換の 1x1 のビットマップを作り、画素を読まない GetDIBits を二度呼んで画面の形を知る
//! (一度目はビット数 0 で見出しを、二度目はその見出しで色の欄を書かせる)。

mod dibits;

#[cfg(kani)]
mod proofs;

use sake_gdi32_core::mono::{self, Cells, SCREEN_BITS};
use sake_num::{Absent, OrAbsent};
use sake_num::Clamped;
use sake::win::args::{DataLength, Hbitmap, Hdc, Index, Number};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use kome::Resource;

use super::api::{BI_BITFIELDS, DIB_RGB_COLORS, HEADER_LEN, header_word};
use super::palette::DEFAULT_ENTRIES;
use super::surface::{Depth, Layout, Quad, Rgb};
use sake_geom::Size;
use super::{Bitmap, Device, Format, Hgdi, Object, Spare};
use sake::end::End;
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::win::state;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::Gdi;
use sake_num::{Ratio, mul_div};
use sake::run::Screen;

/// 画面と同じ形式の関数。
pub static APIS: [Api; 6] = [
    api!(Gdi32, "GetDIBits", get_di_bits),
    api!(Gdi32, "SetDIBits", set_di_bits),
    api!(Gdi32, "GetBitmapBits", get_bitmap_bits),
    api!(Gdi32, "SetBitmapBits", set_bitmap_bits),
    api!(Gdi32, "GetDeviceGammaRamp", get_device_gamma_ramp),
    api!(Gdi32, "GetDeviceCaps", portable get_device_caps),
];

include!(concat!(env!("OUT_DIR"), "/devcaps_table.rs"));

/// 32 ビットの画面の赤・緑・青のマスク。
const MASKS: [u32; 3] = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF];
/// COLORREF・PALETTEINDEX・PALETTERGB の上位のバイト。
const COLORREF: u8 = 0;
const PALETTEINDEX: u8 = 1;
const PALETTERGB: u8 = 2;
/// 白黒のビットマップで白になる灰色の明るさの下限 (guest/devbitmap.golden の mono.gray と mono.dark)。
const MONO_WHITE: u8 = 0x80;
pub(super) use sake_gdi32_core::mono::{BLACK, WHITE};
pub(super) use sake_gdi32_core::mono::stride as mono_stride;

/// ガンマの表の段の数 (赤・緑・青の各 256)。
const RAMP_STEPS: u32 = 3 * 256;

/// 装置のビットマップの BITMAP の 6 個の語 ([`mono::words`])。
pub(super) const fn object((width, height): (u32, u32), format: Format) -> [u32; 6] {
    let cells = match format {
        Format::Screen => Cells::Screen,
        Format::Mono => Cells::Mono,
    };
    mono::words(Size { width, height }, cells)
}

/// SetPixel の色 `value` を、形式 `format` の装置のビットマップの画素の色にする。
///
/// # 契約
/// - 拒む: 32 ビットで、標準のパレットの外か上位の語が 0 でない PALETTEINDEX、COLORREF・PALETTEINDEX・PALETTERGB でない値。白黒で、灰色でない色か COLORREF でない値は `Unsupported`
/// - 後: 32 ビットは COLORREF と PALETTERGB の赤・緑・青そのまま、PALETTEINDEX は標準のパレットのその項目の色。白黒は灰色の明るさが 0x80 以上なら白、他は黒 @test(sake::guests devbitmap::the_default_host_matches_windows)
pub(super) fn rounded(api: &'static str, format: Format, value: u32) -> Result<Rgb, End> {
    let [red, green, blue, kind] = value.to_le_bytes();
    match (format, kind) {
        (Format::Screen, COLORREF | PALETTERGB) => Ok(Rgb { red, green, blue }),
        (Format::Screen, PALETTEINDEX) => {
            if blue != 0 {
                return Err(unsupported(api, Gdi32Case::PaletteIndexHighWord));
            }
            let entry = DEFAULT_ENTRIES.get(usize::from(u16::from_le_bytes([red, green]))).ok_or(unsupported(api, Gdi32Case::PaletteIndexBeyondStock))?;
            let [red, green, blue, _] = entry.to_le_bytes();
            Ok(Rgb { red, green, blue })
        }
        (Format::Mono, COLORREF) => {
            if red != green || green != blue {
                return Err(unsupported(api, Gdi32Case::NonGrayColorToMono));
            }
            Ok(if red >= MONO_WHITE { WHITE } else { BLACK })
        }
        (Format::Screen | Format::Mono, _) => Err(unsupported(api, Gdi32Case::OtherColorForm)),
    }
}

/// 画素を読むときは指定の形式へ走査線を写し、行数を返す。照会時はビット数が 0 なら見出し (幅、高さ、planes 1、32 ビット、BI_BITFIELDS、画素の長さ、他は 0) を書き、32 ビットの BI_BITFIELDS なら見出しに続く赤・緑・青のマスクを書く。最後のエラーは変えず、求めた行の数をビットマップの高さまでに切って返す。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Hbitmap, Number, Number, Va, Va, Number)) -> Result<Reply, End>)]
fn get_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, (dc, bitmap, start, lines, bits, info, usage): (Hdc, Hbitmap, Number, Number, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "GetDIBits";
    if dc.0 == 0 || bitmap.0 == 0 {
        return Ok(Reply::Return(0));
    }
    if ctx.dll().dc_ref(Hgdi(dc.0)).is_none() {
        return Err(unsupported(API, Gdi32Case::NotDc));
    }
    if bits.get() != 0 {
        // 画素の転送: DIB セクションと装置のビットマップからの読み出し (実機で測った規則)。
        let (gdi, core, env) = ctx.parts();
        let args = [start.0, lines.0, bits.get(), info.get(), usage.0];
        return match gdi.bitmap(Hgdi(bitmap.0)) {
            Some(Bitmap::Dib(dib)) => dibits::copy(core.process, env, &dib.into(), dibits::Direction::Read, args),
            Some(Bitmap::Device(device)) => {
                let wanted = abi::read_vec(core.process, env, info, HEADER_LEN).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
                let image = readable(device, header_word(&wanted, 12) >> 16).map_err(|case| unsupported(API, case))?;
                dibits::copy(core.process, env, &image, dibits::Direction::Read, args)
            }
            Some(Bitmap::Artwork(_)) => Err(unsupported(API, Gdi32Case::ArtworkPixels)),
            Some(Bitmap::Default) | None => Err(unsupported(API, Gdi32Case::ReadPixelsNotDibSection)),
        };
    }
    let Some(Bitmap::Device(Device { width, height, format: Format::Screen, .. })) = ctx.dll().bitmap(Hgdi(bitmap.0)) else {
        return Err(unsupported(API, Gdi32Case::OtherDeviceBitmap));
    };
    let (width, height) = (*width, *height);
    if start.0 != 0 {
        return Err(unsupported(API, Gdi32Case::NonzeroStartScan));
    }
    if usage.0 != DIB_RGB_COLORS {
        return Err(unsupported(API, Gdi32Case::DibPalColors));
    }
    let header = abi::read_vec(ctx.core().process, ctx.env(), info, HEADER_LEN).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
    if usize::try_from(header_word(&header, 0)) != Ok(HEADER_LEN) {
        return Err(unsupported(API, Gdi32Case::OtherInfoHeader));
    }
    let count = header_word(&header, 12) >> 16;
    let (at, words) = match (count, header_word(&header, 16)) {
        (0, _) => {
            let image = width.saturating_mul(4).saturating_mul(height);
            (info, vec![40, width, height, SCREEN_BITS << 16 | 1, BI_BITFIELDS, image, 0, 0, 0, 0])
        }
        (SCREEN_BITS, BI_BITFIELDS) => (info.wrapping_add(40), MASKS.to_vec()),
        _ => return Err(unsupported(API, Gdi32Case::OtherBitfieldsLayout)),
    };
    let bytes: Vec<u8> = sake::guest::le_bytes(&words);
    abi::write_bytes(ctx.core().process, ctx.env(), at, &bytes).or_unsupported(API, Gdi32Case::UnwritableBitmapInfo)?;
    Ok(Reply::Return(lines.0.min(height)))
}

/// 白黒の装置のビットマップと既定のビットマップの色表 (ビット 0 は黒、1 は白)。
pub(super) const MONO_TABLE: [Quad; 2] = [Quad { blue: 0, green: 0, red: 0, reserved: 0 }, Quad { blue: 0xFF, green: 0xFF, red: 0xFF, reserved: 0 }];

/// GetDIBits が `bits` ビットの形で読む装置のビットマップの画素: 32 ビットは上の 8 ビットまで含む下から上の行、白黒は
/// 1 ビットの下から上の行。
///
/// Windows 実機 (guest/compatbits.golden・guest/imagelist.golden): 走査線の番号と行の向きと欄の書き方は、同じ形の DIB
/// セクションと同じ。
///
/// # 契約
/// - 拒む: 32 ビットの形式で 32・24・16 ビット、白黒で 32・1 ビットの他の形は `OtherDeviceBitmap`、並びを作れない大きさは `DibBadSize`
/// - 後: 下の行から並べた画素と色表 @test(sake::guests compatbits::the_default_host_matches_windows) @test(sake::guests imagelist::the_default_host_matches_windows)
fn readable(device: &Device, bits: u32) -> Result<dibits::Image<'static>, Gdi32Case> {
    let (depth, palette): (Depth, &'static [Quad]) = match (device.format, bits) {
        (Format::Screen, 32 | 24 | 16) => (Depth::Rgb32, &[]),
        (Format::Mono, 32 | 1) => (Depth::Indexed1, &MONO_TABLE),
        _ => return Err(Gdi32Case::OtherDeviceBitmap),
    };
    let layout = Layout::new(Size { width: device.width.cast_signed(), height: device.height.cast_signed() }, depth).ok_or(Gdi32Case::DibBadSize)?;
    let stride = sake::guest::host_len(layout.stride());
    let width = sake::guest::host_len(device.width);
    let mut rows = Vec::with_capacity(sake::guest::host_len(layout.bytes()));
    if device.format == Format::Screen {
        for row in device.every_raw().chunks(width.max(1)).rev() {
            rows.extend(row.iter().flat_map(|raw| raw.to_le_bytes()));
        }
        return Ok(dibits::Image { store: dibits::Store::Host(rows), layout, palette });
    }
    for row in device.pixels.chunks(width.max(1)).rev() {
        let mut line = vec![0u8; stride];
        mono::pack(row, &mut line);
        rows.extend(line);
    }
    Ok(dibits::Image { store: dibits::Store::Host(rows), layout, palette })
}

/// gdi32 の SetDIBits: バッファの画素を DIB セクションに写す。DC は色表の翻訳にしか要らず、
/// 32 ビット同士なら NULL でも写せる (実機で測った規則)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Hbitmap, Number, Number, Va, Va, Number)) -> Result<Reply, End>)]
fn set_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, (dc, bitmap, start, lines, bits, info, usage): (Hdc, Hbitmap, Number, Number, Va, Va, Number)) -> Result<Reply, End> {
    const API: &str = "SetDIBits";
    if bitmap.0 == 0 {
        return Ok(Reply::Return(0));
    }
    if dc.0 != 0 && ctx.dll().dc_ref(Hgdi(dc.0)).is_none() {
        return Err(unsupported(API, Gdi32Case::NotDc));
    }
    let (gdi, core, env) = ctx.parts();
    let Some(Bitmap::Dib(dib)) = gdi.bitmap(Hgdi(bitmap.0)) else {
        return Err(unsupported(API, Gdi32Case::NotDibSection));
    };
    dibits::copy(core.process, env, &dib.into(), dibits::Direction::Write, [start.0, lines.0, bits.get(), info.get(), usage.0])
}

/// 赤・緑・青の各 256 段の恒等の表 (段 i は i * 257) を書き、最後のエラーを 0 にして TRUE。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
fn get_device_gamma_ramp(ctx: &mut Ctx<'_, '_, Gdi>, (dc, ramp): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "GetDeviceGammaRamp";
    if ctx.dll().dc_ref(Hgdi(dc.0)).is_none() {
        return Err(unsupported(API, Gdi32Case::NotDc));
    }
    let bytes: Vec<u8> = (0..RAMP_STEPS).flat_map(|step| u16::clamped((step % 256).saturating_mul(257)).to_le_bytes()).collect();
    abi::write_bytes(ctx.core().process, ctx.env(), ramp, &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// 1 インチの長さ (0.1 mm の単位)。
const INCH_TENTHS: i32 = 254;
/// 画面の 1 インチの画素の数の 10 倍 (96 DPI)。
const DPI_TENTHS: i32 = 960;

/// 既定の画面で測った GetDeviceCaps の番号 `index` の値 `value` の、画面 `screen` での値。大きさの番号だけが画面で変わる。
///
/// # 契約
/// - 後: HORZRES・DESKTOPHORZRES は画面の幅、VERTRES・DESKTOPVERTRES は高さ、HORZSIZE・VERTSIZE は 96 DPI での長さ (mm、四捨五入)、他は `value` @test(the_devcaps_scenario_translated_matches_windows) @test(sake::guests screenhd::the_default_host_matches_windows) @kani(gdi_caps_follow_the_screen)
fn caps_on(screen: Screen, index: i32, value: i32) -> i32 {
    let (width, height) = screen.size();
    match index {
        8 | 118 => width,
        10 | 117 => height,
        4 => mul_div(width, Ratio { num: INCH_TENTHS, den: DPI_TENTHS }),
        6 => mul_div(height, Ratio { num: INCH_TENTHS, den: DPI_TENTHS }),
        _ => value,
    }
}

/// 画面 `screen` の能力の `index` 番の答え。
///
/// # 契約
/// - 後: 測った値を [`caps_on`] で画面の大きさに合わせた値。測った番号の外は 0 @test(sake::guests dibcaps::the_default_host_matches_windows) @kani(gdi_no_system_palette)
pub(super) fn told_cap(screen: Screen, index: i32) -> i32 {
    let value = usize::try_from(index).ok().and_then(|index| DEVICE_CAPS.get(index)).copied().absent(Absent::NotFound, 0);
    caps_on(screen, index, value)
}

/// # 契約
/// - 拒む: DC でない GDI のオブジェクト、測った範囲の外の番号は `End`
/// - 後: 画面・ウィンドウ・メモリ DC (選んだビットマップによらない) は、番号 0x00-0x7F なら測った値 (HORZRES 1024、VERTRES 768、BITSPIXEL 32、LOGPIXELSX・LOGPIXELSY 96、VREFRESH 64 など)、他の番号は 0 を返し、最後のエラーを変えない。GDI のハンドルでも DC でもない値 (NULL を含む) は 0 と ERROR_INVALID_HANDLE @test(the_devcaps_scenario_translated_matches_windows) @test(sake::guests dibcaps::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Index)) -> Result<Reply, End>)]
fn get_device_caps(ctx: &mut Ctx<'_, '_, Gdi>, (dc, index): (Hdc, Index)) -> Result<Reply, End> {
    const API: &str = "GetDeviceCaps";
    // 選んだビットマップは値を変えない (guest/dibcaps.golden)。DC の有無だけを調べる。
    let object = ctx.dll().get(Hgdi(dc.0));
    if object.is_some() && !matches!(object, Some(Object::Dc(_))) {
        return Err(unsupported(API, Gdi32Case::NonDcGdiObject));
    }
    if object.is_none() {
        return ctx.fail(NOT_DC_ERROR, 0);
    }
    let index = index.0.cast_signed();
    if index < MEASURED_CAPS.0 || index > MEASURED_CAPS.1 {
        return Err(unsupported(API, Gdi32Case::IndexOutsideMeasured));
    }
    Ok(Reply::Return(told_cap(ctx.dll().windows.screen(), index).cast_unsigned()))
}

/// 32 ビットの装置のビットマップのビット列 (上の行から、一画素 4 バイトの青・緑・赤・上の 8 ビット)。
///
/// # 契約
/// - 後: 画素ごとに青・緑・赤と上の 8 ビットの 4 バイト @test(sake::guests loadbitmap::the_default_host_matches_windows) @kani(gdi_screen_bits_spare)
fn screen_bits(device: &Device) -> Vec<u8> {
    let raws = device.every_raw();
    let mut bytes = Vec::with_capacity(size_of_val(raws.as_slice()));
    for raw in &raws {
        bytes.extend_from_slice(&raw.to_le_bytes());
    }
    bytes
}

/// 詰めた DIB から読んだ画素 `pixels` の、32 ビットの装置のビットマップを作る (LoadBitmapA)。
///
/// # 契約
/// - 拒む: 画素の数が幅 × 高さでなければ `End` (内部の不変条件の違反)、オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 画面と同じ 32 ビットのビットマップのハンドル @test(sake::guests loadbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32, super::packed::Pixels) -> Result<u32, End>)]
pub fn insert_packed(ctx: &mut Ctx<'_, '_, Gdi>, width: u32, height: u32, pixels: super::packed::Pixels) -> Result<u32, End> {
    if !mono::fills(pixels.colors.len(), Size { width, height }) {
        return Err(state("詰めた DIB の画素の数"));
    }
    let device = Device { width, height, format: Format::Screen, pixels: pixels.colors, spare: pixels.spare.map(Spare::Kept).absent(Absent::Omitted, Spare::Zero) };
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Device(device), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(handle.0)
}

/// 詰めた DIB から読んだ画素の色 `colors` の、白黒の装置のビットマップを作る (ImageList_Read のマスク)。
///
/// # 契約
/// - 拒む: 画素の数が幅 × 高さでないか、黒でも白でもない色なら `End` (内部の不変条件の違反)、オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 白黒のビットマップのハンドル @test(sake::guests imagelist::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32, Vec<Rgb>) -> Result<u32, End>)]
pub fn insert_mono(ctx: &mut Ctx<'_, '_, Gdi>, width: u32, height: u32, colors: Vec<Rgb>) -> Result<u32, End> {
    if !mono::fills(colors.len(), Size { width, height }) || colors.iter().any(|color| *color != WHITE && *color != BLACK) {
        return Err(state("白黒の詰めた DIB の画素"));
    }
    let device = Device { width, height, format: Format::Mono, pixels: colors, spare: Spare::Zero };
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Device(device), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(handle.0)
}

/// GetBitmapBits: ビットマップのビット列を読む。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 写したバイト数 (ビットマップのバイト数と `count` の小さい方。負の `count` は全部)。白黒は行を 16 ビットへ揃えたビット、32 ビットは上の行から一画素 4 バイトの青・緑・赤・上の 8 ビット。NULL やビットマップでなければ 0。最後のエラーは変えない @test(sake::guests devbitmap::the_default_host_matches_windows) @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hbitmap, DataLength, Va)) -> Result<Reply, End>)]
fn get_bitmap_bits(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap, count, bits): (Hbitmap, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetBitmapBits";
    let Some(Bitmap::Device(device)) = ctx.dll().bitmap(Hgdi(bitmap.0)) else {
        return Ok(Reply::Return(0));
    };
    let bytes = match device.format {
        Format::Mono => mono::bits(&device.pixels, Size { width: device.width, height: device.height }),
        Format::Screen => screen_bits(device),
    };
    let total = bytes.len();
    let want = if count.0.cast_signed() < 0 { total } else { usize::clamped(count.0).min(total) };
    if bits.get() != 0 && want > 0 && abi::write_bytes(ctx.core().process, ctx.env(), bits, bytes.get(..want).ok_or(state("ビットマップの画素の長さ"))?).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    Ok(Reply::Return(u32::clamped(want)))
}

/// SetBitmapBits: ビットマップのビット列を書く。
///
/// # 契約
/// - 拒む: 読めないビット列なら `End`
/// - 後: 使ったバイト数 (ビットマップのバイト数と `count` の小さい方)。NULL やビットマップでなければ 0。最後のエラーは変えない @test(sake::guests devbitmap::the_default_host_matches_windows) @test(sake::guests ddbtops::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hbitmap, DataLength, Va)) -> Result<Reply, End>)]
fn set_bitmap_bits(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap, count, bits): (Hbitmap, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "SetBitmapBits";
    let Some(Bitmap::Device(device)) = ctx.dll().bitmap(Hgdi(bitmap.0)) else {
        return Ok(Reply::Return(0));
    };
    let total = match device.format {
        Format::Mono => sake::guest::host_len(mono_stride(device.width).saturating_mul(device.height)),
        Format::Screen => device.pixels.len().saturating_mul(4),
    };
    let want = usize::clamped(count.0).min(total);
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), bits, want).or_unsupported(API, Gdi32Case::UnreadableBits)?;
    let Some(device) = ctx.dll_mut().device_mut(Hgdi(bitmap.0)) else {
        return Err(state("ビットマップの参照"));
    };
    match device.format {
        Format::Mono => apply_mono_bits(device, &bytes),
        Format::Screen => {
            let mut whole = screen_bits(device);
            for (slot, byte) in whole.iter_mut().zip(&bytes) {
                *slot = *byte;
            }
            apply_screen_bits(device, &whole);
        }
    }
    Ok(Reply::Return(u32::clamped(want)))
}

/// 32 ビットの装置のビットマップの先頭の画素を、画素 4 バイトの並び `bytes` にする。
///
/// # 契約
/// - 後: 4 バイト揃った画素の青・緑・赤と上の 8 ビットを、上の行から順に写す。揃わない終わりのバイトは写さない @test(sake::guests ddbtops::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Device, &[u8]))]
pub(super) fn apply_screen_bits(device: &mut Device, bytes: &[u8]) {
    for (pixel, &[blue, green, red, _]) in device.pixels.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *pixel = Rgb { red, green, blue };
    }
    device.write_spare(0, bytes);
}

/// ビット列を白黒の画素へ展開する ([`mono::unpack`])。
pub(super) fn apply_mono_bits(device: &mut Device, bytes: &[u8]) {
    let size = Size { width: device.width, height: device.height };
    mono::unpack(&mut device.pixels, size, bytes);
}
