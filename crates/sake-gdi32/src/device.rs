//! 画面と同じ形式の関数: GetDIBits・GetDeviceGammaRamp・GetDeviceCaps。
//!
//! 画面は 32 ビットの色 (guest/screen.golden の Windows 実機)。SDL 1.2 の DIB_SussScreenDepth は
//! 画面の DC と互換の 1x1 のビットマップを作り、画素を読まない GetDIBits を二度呼んで画面の形を知る
//! (一度目はビット数 0 で見出しを、二度目はその見出しで色の欄を書かせる)。


use sake_gdi32_core::mono::{self, Cells};
use sake_num::{Absent, OrAbsent};
use kome::Resource;

use sake_gdi32_core::{bitmapbits, devcaps};
use sake_gdi32_core::dibits::calls::{self, Scanning};
use super::surface::Rgb;
use sake_geom::Size;
use sake_gdi32_core::queries;
use super::{Bitmap, Device, Format, Hgdi, Object, Spare};
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::error::WinError;
use sake::win::state;
use sake::win::ctx::Ctx;
use crate::Gdi;
use sake::run::Screen;

/// 画面と同じ形式の関数。
pub static APIS: [Api; 6] = [
    api!(Gdi32, "GetDIBits", pure(scanning) calls::get_di_bits),
    api!(Gdi32, "SetDIBits", narrow pure(scanning) calls::set_di_bits),
    api!(Gdi32, "GetBitmapBits", narrow pure(bits) bitmapbits::get_bitmap_bits),
    api!(Gdi32, "SetBitmapBits", narrow pure(bits) bitmapbits::set_bitmap_bits),
    api!(Gdi32, "GetDeviceGammaRamp", narrow pure(ramps) queries::get_device_gamma_ramp),
    api!(Gdi32, "GetDeviceCaps", pure(capabilities) devcaps::get_device_caps),
];

/// ガンマの表を書く関数の借りるもの。
fn ramps<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> queries::Ramp<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    queries::Ramp { table: gdi, guest: sake::win::step::Guest::new(env, process) }
}

/// ビット列を読み書きする関数の借りるもの。
fn bits<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> bitmapbits::Bits<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    bitmapbits::Bits { table: gdi, guest: sake::win::step::Guest::new(env, process) }
}

impl bitmapbits::Table for Gdi {
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        self.bitmap(handle)
    }

    fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device> {
        self.device_mut(handle)
    }
}

include!(concat!(env!("OUT_DIR"), "/devcaps_table.rs"));
pub(super) use sake_gdi32_core::mono::{BLACK, WHITE};

/// 装置のビットマップの BITMAP の 6 個の語 ([`mono::words`])。
pub(super) const fn object((width, height): (u32, u32), format: Format) -> [u32; 6] {
    let cells = match format {
        Format::Screen => Cells::Screen,
        Format::Mono => Cells::Mono,
    };
    mono::words(Size { width, height }, cells)
}

/// 走査線を写す関数の借りるもの。
fn scanning<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Scanning<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Scanning { table: gdi, guest: sake::win::step::Guest::new(env, process) }
}

/// 画面 `screen` の能力の `index` 番の答え (画面がパレットを持たない証明が読む)。
///
/// # 契約
/// - 後: 測った値を画面の大きさに合わせた [`devcaps::told`] の値 @kani(gdi_no_system_palette)
#[cfg(kani)]
pub(super) fn told_cap(screen: Screen, index: i32) -> i32 {
    devcaps::told(&DEVICE_CAPS, screen_size(screen), index)
}

/// 画面の大きさ。
const fn screen_size(screen: Screen) -> Size<i32> {
    let (width, height) = screen.size();
    Size { width, height }
}

/// 能力の関数の借りる表。
fn capabilities<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut dyn devcaps::Table {
    ctx.dll_mut()
}

impl devcaps::Table for Gdi {
    fn is_dc(&self, handle: Hgdi) -> Option<bool> {
        self.get(handle).map(|object| matches!(object, Object::Dc(_)))
    }

    fn measured(&self) -> devcaps::Measured<'_> {
        devcaps::Measured { values: &DEVICE_CAPS, first: MEASURED_CAPS.0, last: MEASURED_CAPS.1, not_dc: NOT_DC_ERROR }
    }

    fn screen(&self) -> Size<i32> {
        screen_size(self.windows.screen())
    }
}

/// 詰めた DIB から読んだ画素 `pixels` の、32 ビットの装置のビットマップを作る (LoadBitmapA)。
///
/// # 契約
/// - 拒む: 画素の数が幅 × 高さでなければ `End` (内部の不変条件の違反)、オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 画面と同じ 32 ビットのビットマップのハンドル @test(sake::guests loadbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Size<u32>, super::packed::Pixels) -> Result<u32, End>)]
pub fn insert_packed(ctx: &mut Ctx<'_, '_, Gdi>, Size { width, height }: Size<u32>, pixels: super::packed::Pixels) -> Result<u32, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Size<u32>, Vec<Rgb>) -> Result<u32, End>)]
pub fn insert_mono(ctx: &mut Ctx<'_, '_, Gdi>, Size { width, height }: Size<u32>, colors: Vec<Rgb>) -> Result<u32, End> {
    if !mono::fills(colors.len(), Size { width, height }) || colors.iter().any(|color| *color != WHITE && *color != BLACK) {
        return Err(state("白黒の詰めた DIB の画素"));
    }
    let device = Device { width, height, format: Format::Mono, pixels: colors, spare: Spare::Zero };
    let handle = ctx.dll_mut().insert(Object::Bitmap(Bitmap::Device(device), None)).ok_or(End::Limit(Resource::Objects))?;
    Ok(handle.0)
}
