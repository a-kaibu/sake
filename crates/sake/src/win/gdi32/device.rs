//! 画面と同じ形式の関数: CreateCompatibleBitmap・GetDIBits・GetDeviceGammaRamp・GetDeviceCaps。
//!
//! 画面は 32 ビットの色 (guest/screen.golden の Windows 実機)。SDL 1.2 の DIB_SussScreenDepth は
//! 画面の DC と互換の 1x1 のビットマップを作り、画素を読まない GetDIBits を二度呼んで画面の形を知る
//! (一度目はビット数 0 で見出しを、二度目はその見出しで色の欄を書かせる)。

mod dibits;
pub(in crate::win::gdi32) mod create;

#[cfg(kani)]
mod proofs;

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use kome::Resource;

use super::api::{BI_BITFIELDS, DIB_RGB_COLORS, HEADER_LEN, header_word};
use super::palette::DEFAULT_ENTRIES;
use super::surface::{Depth, Layout, Quad, Rgb};
use super::{Artwork, Bitmap, Device, Format, Hgdi, Object, Spare, Surface};
use crate::end::End;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::state;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::kernel32::muldiv::mul_div;
use crate::run::Screen;

/// 画面と同じ形式の関数。
pub static APIS: [Api; 8] = [
    api!(Gdi32, "CreateBitmap", create_bitmap),
    api!(Gdi32, "CreateCompatibleBitmap", create_compatible_bitmap),
    api!(Gdi32, "GetDIBits", get_di_bits),
    api!(Gdi32, "SetDIBits", set_di_bits),
    api!(Gdi32, "GetBitmapBits", get_bitmap_bits),
    api!(Gdi32, "SetBitmapBits", set_bitmap_bits),
    api!(Gdi32, "GetDeviceGammaRamp", get_device_gamma_ramp),
    api!(Gdi32, "GetDeviceCaps", get_device_caps),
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
/// - 後: 白黒の行を 16 ビットにそろえたバイト数。あふれは飽和 @test(sake::guests devbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn mono_stride(width: u32) -> u32 {
    (width.saturating_add(15) / 16).saturating_mul(2)
}

/// 装置のビットマップの BITMAP の 6 個の語 (型 0、幅、高さ、2 バイトへ揃えた行の幅、planes 1 と
/// ビット数、画素の場所 NULL)。
///
/// # 契約
/// - 後: BITMAP の語の並び (32 ビットは行の幅が幅の 4 倍、白黒は幅を 16 ビットへ揃えたバイト数。あふれは飽和) @test(sake::guests devbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn((u32, u32), Format) -> [u32; 6])]
pub(super) const fn object((width, height): (u32, u32), format: Format) -> [u32; 6] {
    let (bits, row) = match format {
        Format::Screen => (SCREEN_BITS, width.saturating_mul(4)),
        Format::Mono => (1, mono_stride(width)),
    };
    [0, width, height, row, bits << 16 | 1, 0]
}

/// 装置のビットマップの画素の数の上限 (4096 × 4096)。
const MAX_PIXELS: u32 = 1 << 24;

/// 装置のビットマップを登録してハンドルを返す。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: ハンドルの返り値
/// - 変える: ctx
/// - 失敗: 何も変えない
fn insert_device(ctx: &mut Ctx<'_, '_, Gdi>, bitmap: Device) -> Result<Reply, End> {
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Device(bitmap), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: `data` が 0 でなければ、白黒なら行を 16 ビットへ揃えたビットの並び (MSB 先) がゲストのメモリにある
/// - 拒む: 大きさが正でない、画素が多すぎる、planes・ビット数が白黒 (1, 1) でない、読めなければ `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 白黒の装置のビットマップを作りハンドルを返す。ビット 1 は白、0 は黒。`data` が 0 なら全部黒
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, (width, height, planes, bits, data): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateBitmap";
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 {
        return Err(unsupported(API, Gdi32Case::NonPositiveSize));
    }
    if planes != 1 || bits != 1 {
        return Err(unsupported(API, Gdi32Case::NotMonochromeBitmap));
    }
    let count = width.saturating_mul(height);
    if count > MAX_PIXELS {
        return Err(unsupported(API, Gdi32Case::TooManyPixels));
    }
    let pixels = vec![BLACK; crate::guest::host_len(count)];
    let mut device = Device { width, height, format: Format::Mono, pixels, spare: Spare::Zero };
    if data != 0 {
        let total = mono_stride(width).saturating_mul(height);
        let mut bytes = Vec::new();
        for i in 0..total {
            let Some(byte) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(data.checked_add(i).ok_or(state("画素のメモリ"))?), 1).or_none()? else { return Err(unsupported(API, Gdi32Case::UnreadablePixelsOf)) };
            bytes.push(byte.first().copied().unwrap_or(0));
        }
        apply_mono_bits(&mut device, &bytes);
    }
    insert_device(ctx, device)
}

/// # 契約
/// - 拒む: DC でない、既定でないビットマップを選んだメモリ DC、大きさが正でない、画素が多すぎれば `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 画面かウィンドウの DC なら画面と同じ 32 ビット、既定のビットマップを選んだメモリ DC なら白黒の、全ての画素が黒の装置のビットマップを作り、ハンドルを返す。最後のエラーは変えない @test(sake::guests devbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_compatible_bitmap(ctx: &mut Ctx<'_, '_, Gdi>, (dc, cx, cy): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateCompatibleBitmap";
    let default = ctx.dll().default_bitmap();
    let format = match ctx.dll().dc_ref(Hgdi(dc)).map(|dc| dc.surface) {
        Some(Surface::Screen | Surface::Window(_)) => Format::Screen,
        Some(Surface::Bitmap(bitmap)) if bitmap == default => Format::Mono,
        Some(Surface::Bitmap(_)) => return Err(unsupported(API, Gdi32Case::CompatibleBitmapOfMemoryDcWithBitmap)),
        None => return Err(unsupported(API, Gdi32Case::NotDc)),
    };
    if cx.cast_signed() <= 0 || cy.cast_signed() <= 0 {
        return Err(unsupported(API, Gdi32Case::NonPositiveSize));
    }
    let count = cx.saturating_mul(cy);
    if count > MAX_PIXELS {
        return Err(unsupported(API, Gdi32Case::TooManyPixels));
    }
    let pixels = vec![BLACK; crate::guest::host_len(count)];
    insert_device(ctx, Device { width: cx, height: cy, format, pixels, spare: Spare::Zero })
}

/// SetPixel の色 `value` を、形式 `format` の装置のビットマップの画素の色にする。
///
/// # 契約
/// - 拒む: 32 ビットで、標準のパレットの外か上位の語が 0 でない PALETTEINDEX、COLORREF・PALETTEINDEX・PALETTERGB でない値。白黒で、灰色でない色か COLORREF でない値は `Unsupported`
/// - 後: 32 ビットは COLORREF と PALETTERGB の赤・緑・青そのまま、PALETTEINDEX は標準のパレットのその項目の色。白黒は灰色の明るさが 0x80 以上なら白、他は黒 @test(sake::guests devbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, Format, u32) -> Result<Rgb, End>)]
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

/// 白黒のビットマップへ塗るブラシの色の網かけ (装置の座標の x + y が偶数の画素と奇数の画素の色)。
///
/// # 契約
/// - 拒む: 灰色でない色と、黒・白・0x7F7F7F・0x808080 でない灰色は `Unsupported`
/// - 後: 黒と白はその色の一色。0x7F7F7F と 0x808080 は偶数が白、奇数が黒の市松 (guest/devbitmap.golden の mono.blt.gray・mono.blt.dark) @test(sake::guests devbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&str, Rgb) -> Result<[Rgb; 2], End>)]
pub(super) fn mono_brush(api: &'static str, color: Rgb) -> Result<[Rgb; 2], End> {
    if color.red != color.green || color.green != color.blue {
        return Err(unsupported(api, Gdi32Case::NonGrayBrushToMono));
    }
    match color.red {
        0 => Ok([BLACK, BLACK]),
        0xFF => Ok([WHITE, WHITE]),
        MONO_CHECKER_DARK | MONO_CHECKER_LIGHT => Ok([WHITE, BLACK]),
        _ => Err(unsupported(api, Gdi32Case::UnmeasuredGrayBrushToMono)),
    }
}

/// 白黒のビットマップへ市松の網かけで塗る、測った灰色のブラシの明るさ。
const MONO_CHECKER_DARK: u8 = 0x7F;
const MONO_CHECKER_LIGHT: u8 = 0x80;

/// # 契約
/// - 拒む: DC でない、画素を読むときに既定のビットマップか [`readable`] か dibits::copy が拒む形、照会時に画面形式の装置のビットマップ以外・0 以外の始めの行・DIB_PAL_COLORS・不正な BITMAPINFO なら End
/// - 後: 画素を読むときは指定の形式へ走査線を写し、行数を返す。照会時はビット数が 0 なら見出し (幅、高さ、planes 1、32 ビット、BI_BITFIELDS、画素の長さ、他は 0) を書き、32 ビットの BI_BITFIELDS なら見出しに続く赤・緑・青のマスクを書く。最後のエラーは変えず、求めた行の数をビットマップの高さまでに切って返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しを読むために借りる。書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, (dc, bitmap, start, lines, bits, info, usage): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetDIBits";
    if dc == 0 || bitmap == 0 {
        return Ok(Reply::Return(0));
    }
    if ctx.dll().dc_ref(Hgdi(dc)).is_none() {
        return Err(unsupported(API, Gdi32Case::NotDc));
    }
    if bits != 0 {
        // 画素の転送: DIB セクションと装置のビットマップからの読み出し (実機で測った規則)。
        let (gdi, core, env) = ctx.parts();
        let args = [start, lines, bits, info, usage];
        return match gdi.bitmap(Hgdi(bitmap)) {
            Some(Bitmap::Dib(dib)) => dibits::copy(core.process, env, &dib.into(), dibits::Direction::Read, args),
            Some(Bitmap::Device(device)) => {
                let wanted = abi::read_vec(core.process, env, Va::new(info), HEADER_LEN).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
                let image = readable(device, header_word(&wanted, 12) >> 16).map_err(|case| unsupported(API, case))?;
                dibits::copy(core.process, env, &image, dibits::Direction::Read, args)
            }
            Some(Bitmap::Artwork(_)) => Err(unsupported(API, Gdi32Case::ArtworkPixels)),
            Some(Bitmap::Default) | None => Err(unsupported(API, Gdi32Case::ReadPixelsNotDibSection)),
        };
    }
    let Some(Bitmap::Device(Device { width, height, format: Format::Screen, .. })) = ctx.dll().bitmap(Hgdi(bitmap)) else {
        return Err(unsupported(API, Gdi32Case::OtherDeviceBitmap));
    };
    let (width, height) = (*width, *height);
    if start != 0 {
        return Err(unsupported(API, Gdi32Case::NonzeroStartScan));
    }
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(API, Gdi32Case::DibPalColors));
    }
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(info), HEADER_LEN).or_unsupported(API, Gdi32Case::UnreadableBitmapInfo)?;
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
    let bytes: Vec<u8> = crate::guest::le_bytes(&words);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(at), &bytes).or_unsupported(API, Gdi32Case::UnwritableBitmapInfo)?;
    Ok(Reply::Return(lines.min(height)))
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
/// - 拒む: 32 ビットの形式で 32・24・16 ビット、白黒で 32・1 ビットの他の形は `OtherDeviceBitmap`、32 ビットで読む画素の上の 8 ビットが分からなければ `UnmeasuredSpareBytes`、並びを作れない大きさは `DibBadSize`
/// - 後: 下の行から並べた画素と色表 @test(sake::guests compatbits::the_default_host_matches_windows) @test(sake::guests imagelist::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットの数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Device, u32) -> Result<dibits::Image, Gdi32Case>)]
fn readable(device: &Device, bits: u32) -> Result<dibits::Image<'static>, Gdi32Case> {
    let (depth, palette): (Depth, &'static [Quad]) = match (device.format, bits) {
        (Format::Screen, 32 | 24 | 16) => (Depth::Rgb32, &[]),
        (Format::Mono, 32 | 1) => (Depth::Indexed1, &MONO_TABLE),
        _ => return Err(Gdi32Case::OtherDeviceBitmap),
    };
    let layout = Layout::new(device.width.cast_signed(), device.height.cast_signed(), depth).ok_or(Gdi32Case::DibBadSize)?;
    let stride = crate::guest::host_len(layout.stride());
    let width = crate::guest::host_len(device.width);
    let mut rows = Vec::with_capacity(crate::guest::host_len(layout.bytes()));
    for (y, row) in device.pixels.chunks(width.max(1)).enumerate().rev() {
        let mut line = vec![0u8; stride];
        for (x, color) in row.iter().enumerate() {
            match device.format {
                Format::Screen => {
                    // 32 ビットの他の形は上の 8 ビットを写さない。
                    let top = match device.spare_of(y.saturating_mul(width).saturating_add(x)) {
                        Some(top) => top,
                        None if bits == SCREEN_BITS => return Err(Gdi32Case::UnmeasuredSpareBytes),
                        None => 0,
                    };
                    if let Some(slot) = line.get_mut(x.saturating_mul(4)..x.saturating_mul(4).saturating_add(4)) {
                        slot.copy_from_slice(&[color.blue, color.green, color.red, top]);
                    }
                }
                Format::Mono => {
                    if *color == WHITE && let Some(byte) = line.get_mut(x / 8) {
                        *byte |= 0x80u8 >> (x % 8);
                    }
                }
            }
        }
        rows.extend(line);
    }
    Ok(dibits::Image { store: dibits::Store::Host(rows), layout, palette })
}

/// gdi32 の SetDIBits: バッファの画素を DIB セクションに写す。DC は色表の翻訳にしか要らず、
/// 32 ビット同士なら NULL でも写せる (実機で測った規則)。
///
/// # 契約
/// - 拒む: DC でないハンドル (NULL は除く)、DIB セクションでないビットマップ、`dibits::copy` の拒むものは `End`
/// - 後: 走査線を写して写した行の数を返す。ビットマップが NULL なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `dibits::copy` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_di_bits(ctx: &mut Ctx<'_, '_, Gdi>, (dc, bitmap, start, lines, bits, info, usage): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetDIBits";
    if bitmap == 0 {
        return Ok(Reply::Return(0));
    }
    if dc != 0 && ctx.dll().dc_ref(Hgdi(dc)).is_none() {
        return Err(unsupported(API, Gdi32Case::NotDc));
    }
    let (gdi, core, env) = ctx.parts();
    let Some(Bitmap::Dib(dib)) = gdi.bitmap(Hgdi(bitmap)) else {
        return Err(unsupported(API, Gdi32Case::NotDibSection));
    };
    dibits::copy(core.process, env, &dib.into(), dibits::Direction::Write, [start, lines, bits, info, usage])
}

/// # 契約
/// - 拒む: DC でない、書けない出力先なら `End`
/// - 後: 赤・緑・青の各 256 段の恒等の表 (段 i は i * 257) を書き、最後のエラーを 0 にして TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_device_gamma_ramp(ctx: &mut Ctx<'_, '_, Gdi>, (dc, ramp): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetDeviceGammaRamp";
    if ctx.dll().dc_ref(Hgdi(dc)).is_none() {
        return Err(unsupported(API, Gdi32Case::NotDc));
    }
    let bytes: Vec<u8> = (0..RAMP_STEPS).flat_map(|step| u16::try_from((step % 256).saturating_mul(257)).unwrap_or(u16::MAX).to_le_bytes()).collect();
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(ramp), &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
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
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Screen, i32, i32) -> i32)]
fn caps_on(screen: Screen, index: i32, value: i32) -> i32 {
    let (width, height) = screen.size();
    match index {
        8 | 118 => width,
        10 | 117 => height,
        4 => mul_div(width, INCH_TENTHS, DPI_TENTHS),
        6 => mul_div(height, INCH_TENTHS, DPI_TENTHS),
        _ => value,
    }
}

/// # 契約
/// - 拒む: DC でない GDI のオブジェクト、測った範囲の外の番号は `End`
/// - 後: 画面・ウィンドウ・メモリ DC (選んだビットマップによらない) は、番号 0x00-0x7F なら測った値 (HORZRES 1024、VERTRES 768、BITSPIXEL 32、LOGPIXELSX・LOGPIXELSY 96、VREFRESH 64 など)、他の番号は 0 を返し、最後のエラーを変えない。GDI のハンドルでも DC でもない値 (NULL を含む) は 0 と ERROR_INVALID_HANDLE @test(the_devcaps_scenario_translated_matches_windows) @test(sake::guests dibcaps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_device_caps(ctx: &mut Ctx<'_, '_, Gdi>, (dc, index): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetDeviceCaps";
    // 選んだビットマップは値を変えない (guest/dibcaps.golden)。DC の有無だけを調べる。
    let object = ctx.dll().get(Hgdi(dc));
    if object.is_some() && !matches!(object, Some(Object::Dc(_))) {
        return Err(unsupported(API, Gdi32Case::NonDcGdiObject));
    }
    if object.is_none() {
        return ctx.fail(NOT_DC_ERROR, 0);
    }
    let index = index.cast_signed();
    if index < MEASURED_CAPS.0 || index > MEASURED_CAPS.1 {
        return Err(unsupported(API, Gdi32Case::IndexOutsideMeasured));
    }
    let value = usize::try_from(index).ok().and_then(|index| DEVICE_CAPS.get(index)).copied().unwrap_or(0);
    Ok(Reply::Return(caps_on(super::needs::screen(ctx), index, value).cast_unsigned()))
}

/// 白黒のビットマップのビット列: 行は 16 ビットへ揃えたバイト数、ビットは MSB 先で 1 は白。
///
/// # 契約
/// - 前: `pixels` は幅×高さの画素 @type(Device)
/// - 拒む: なし
/// - 後: ビット列 @test(sake::guests devbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Device) -> Vec<u8>)]
fn mono_bits(device: &Device) -> Vec<u8> {
    let row_bytes = mono_stride(device.width);
    let mut bytes = vec![0u8; crate::guest::host_len(row_bytes.saturating_mul(device.height))];
    for y in 0..device.height {
        for x in 0..device.width {
            let index = crate::guest::host_len(y.saturating_mul(device.width).saturating_add(x));
            let white = device.pixels.get(index).is_some_and(|p| *p == WHITE);
            if white {
                let at = crate::guest::host_len(y.saturating_mul(row_bytes).saturating_add(x / 8));
                let bit = 7u32.saturating_sub(x % 8);
                if let Some(byte) = bytes.get_mut(at) {
                    *byte |= 1u8.checked_shl(bit).unwrap_or(0);
                }
            }
        }
    }
    bytes
}

/// 32 ビットの装置のビットマップのビット列 (上の行から、一画素 4 バイトの青・緑・赤・上の 8 ビット)。
///
/// # 契約
/// - 拒む: 上の 8 ビットの値を測っていない描画で書いた画素があれば `None`
/// - 後: 画素ごとに青・緑・赤と上の 8 ビットの 4 バイト @test(sake::guests loadbitmap::the_default_host_matches_windows) @kani(gdi_screen_bits_spare)
///
/// 篩型で絞らない: 整数を受け取らず、画素を並べるだけ
#[flux_rs::spec(fn(&Device) -> Option<Vec<u8>>)]
fn screen_bits(device: &Device) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(device.pixels.len().saturating_mul(4));
    for (index, color) in device.pixels.iter().enumerate() {
        bytes.extend_from_slice(&[color.blue, color.green, color.red, device.spare_of(index)?]);
    }
    Some(bytes)
}

/// 詰めた DIB から読んだ画素 `pixels` の、32 ビットの装置のビットマップを作る (LoadBitmapA)。
///
/// # 契約
/// - 拒む: 画素の数が幅 × 高さでなければ `End` (内部の不変条件の違反)、オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 画面と同じ 32 ビットのビットマップのハンドル @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 大きさは `packed::header_of` が作ったもの (16M 画素以下)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32, super::packed::Pixels) -> Result<u32, End>)]
pub(in crate::win) fn insert_packed(ctx: &mut Ctx<'_, '_, Gdi>, width: u32, height: u32, pixels: super::packed::Pixels) -> Result<u32, End> {
    if u64::try_from(pixels.colors.len()).ok() != Some(u64::from(width).saturating_mul(u64::from(height))) {
        return Err(state("詰めた DIB の画素の数"));
    }
    let device = Device { width, height, format: Format::Screen, pixels: pixels.colors, spare: pixels.spare.map_or(Spare::Zero, Spare::Kept) };
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Device(device), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(handle.0)
}

/// 詰めた DIB から読んだ画素の色 `colors` の、白黒の装置のビットマップを作る (ImageList_Read のマスク)。
///
/// # 契約
/// - 拒む: 画素の数が幅 × 高さでないか、黒でも白でもない色なら `End` (内部の不変条件の違反)、オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 白黒のビットマップのハンドル @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 大きさは `packed::header_of` が作ったもの (16M 画素以下)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32, Vec<Rgb>) -> Result<u32, End>)]
pub(in crate::win) fn insert_mono(ctx: &mut Ctx<'_, '_, Gdi>, width: u32, height: u32, colors: Vec<Rgb>) -> Result<u32, End> {
    let whole = u64::try_from(colors.len()).ok() == Some(u64::from(width).saturating_mul(u64::from(height)));
    if !whole || colors.iter().any(|color| *color != WHITE && *color != BLACK) {
        return Err(state("白黒の詰めた DIB の画素"));
    }
    let device = Device { width, height, format: Format::Mono, pixels: colors, spare: Spare::Zero };
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Device(device), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(handle.0)
}

/// システムのカーソルの色の面の写しのビットマップを作る (GetIconInfo)。絵は Windows のものなので、画素は持たない。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 画面と同じ 32 ビットのビットマップのハンドル。選ぶか画素に触れる関数は止まる @test(sake::guests iconinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 大きさは呼ぶ側の表の値 (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32) -> Result<u32, End>)]
pub(in crate::win) fn insert_artwork(ctx: &mut Ctx<'_, '_, Gdi>, width: u32, height: u32) -> Result<u32, End> {
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Artwork(Artwork { width, height }), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(handle.0)
}

/// GetBitmapBits: ビットマップのビット列を読む。
///
/// # 契約
/// - 拒む: 上の 8 ビットの値を測っていない描画で書いた画素のあるビットマップ、書けない出力先なら `End`
/// - 後: 写したバイト数 (ビットマップのバイト数と `count` の小さい方。負の `count` は全部)。白黒は行を 16 ビットへ揃えたビット、32 ビットは上の行から一画素 4 バイトの青・緑・赤・上の 8 ビット (LoadBitmapA が残したもの、他は 0)。NULL やビットマップでなければ 0。最後のエラーは変えない @test(sake::guests devbitmap::the_default_host_matches_windows) @test(sake::guests loadbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_bitmap_bits(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap, count, bits): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetBitmapBits";
    let Some(Bitmap::Device(device)) = ctx.dll().bitmap(Hgdi(bitmap)) else {
        return Ok(Reply::Return(0));
    };
    let bytes = match device.format {
        Format::Mono => mono_bits(device),
        Format::Screen => screen_bits(device).ok_or(unsupported(API, Gdi32Case::UnmeasuredSpareBytes))?,
    };
    let total = bytes.len();
    let want = if count.cast_signed() < 0 { total } else { usize::try_from(count).unwrap_or(usize::MAX).min(total) };
    if bits != 0 && want > 0 && abi::write_bytes(ctx.core().process, ctx.env(), Va::new(bits), bytes.get(..want).unwrap_or(&[])).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    Ok(Reply::Return(u32::try_from(want).unwrap_or(0)))
}

/// SetBitmapBits: ビットマップのビット列を書く。
///
/// # 契約
/// - 拒む: 白黒でないビットマップ、読めないビット列なら `End`
/// - 後: 使ったバイト数 (ビットマップのバイト数と `count` の小さい方)。NULL やビットマップでなければ 0。最後のエラーは変えない @test(sake::guests devbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_bitmap_bits(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap, count, bits): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetBitmapBits";
    let Some(Bitmap::Device(device)) = ctx.dll().bitmap(Hgdi(bitmap)) else {
        return Ok(Reply::Return(0));
    };
    if device.format != Format::Mono {
        return Err(unsupported(API, Gdi32Case::NotMonochromeBitmap));
    }
    let total = crate::guest::host_len(mono_stride(device.width).saturating_mul(device.height));
    let want = usize::try_from(count).unwrap_or(usize::MAX).min(total);
    let mut bytes = Vec::new();
    for i in 0..want {
        let Some(byte) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(bits.checked_add(u32::try_from(i).unwrap_or(0)).ok_or(state("ビット列のメモリ"))?), 1).or_none()? else { return Err(unsupported(API, Gdi32Case::UnreadableBits)) };
        bytes.push(byte.first().copied().unwrap_or(0));
    }
    let Some(device) = ctx.dll_mut().device_mut(Hgdi(bitmap)) else {
        return Err(state("ビットマップの参照"));
    };
    apply_mono_bits(device, &bytes);
    Ok(Reply::Return(u32::try_from(want).unwrap_or(0)))
}

/// # 契約
/// - 前: device は白黒の装置のビットマップ
/// - 後: 行を 16 ビットにそろえ、上位ビットから 1 を白、0 を黒として展開する。足りないバイトに対応する画素は変えない
/// - 変える: device
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Device, &[u8]))]
fn apply_mono_bits(device: &mut Device, bytes: &[u8]) {
    let row_bytes = mono_stride(device.width);
    for y in 0..device.height {
        for x in 0..device.width {
            let at = crate::guest::host_len(y.saturating_mul(row_bytes).saturating_add(x / 8));
            // 書かれなかったバイトの画素はそのまま。
            let Some(byte) = bytes.get(at) else { continue };
            let bit = 7u32.saturating_sub(x % 8);
            let white = byte.checked_shr(bit).unwrap_or(0) & 1 == 1;
            let index = crate::guest::host_len(y.saturating_mul(device.width).saturating_add(x));
            if let Some(pixel) = device.pixels.get_mut(index) {
                *pixel = if white { WHITE } else { BLACK };
            }
        }
    }
}
