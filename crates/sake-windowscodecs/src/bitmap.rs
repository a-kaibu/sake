//! IWICBitmap とその据え付け (IWICBitmapLock)。
//!
//! 全て Windows 実機 (guest/wicbitmap.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 画素はプロセスのヒープのブロックに持つ。CreateBitmapFromSource の作り方で、源を初めて使うときに全て写すもの
//!   ([`Pixels::Pending`]) と、写さずに毎回源を読むもの ([`Pixels::View`]) もある。
//! - 書く据え付けは一つだけで、その間は CopyPixels も断る。ただし [`Pixels::View`] の CopyPixels は源を読むので断らない。
//! - 始まりがバイトの途中の据え付けと [`Pixels::View`] の据え付けは別のブロックに写しを作る。書く据え付けなら、外すときに
//!   ビットマップの画素へ書き戻す ([`Pixels::View`] の書き込みは捨てる)。
//! - WICCreateBitmapFromSection のビットマップ ([`Pixels::Section`]) は、共有メモリの読むだけの見え方を画素にする。

use sake_windowscodecs_core::object::releasing;
use sake_image::{Format, Palette, Rect, Size};

pub use sake_windowscodecs_core::bitmap::Held;
pub(super) use sake_windowscodecs_core::bitmap::{Bitmap, Pixels};
use super::Windowscodecs;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::source::calls as sourcing;
use super::cases::WindowscodecsCase;
use super::format::guid_of;
use super::foreign::{lazy, view};
use super::loads;
use super::needs;
use super::objects::{Halt, Object, drop_reference, given, made, object, object_mut, palette_at, read_many, releasing, replied, retain, settled, write, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::buffer::{Lines, aligned};
use sake_windowscodecs_core::grid::{Grid, column, end_column, lines};
use sake_windowscodecs_core::lock::{Access, Locks};
use sake_windowscodecs_core::rect::inside;
use sake_windowscodecs_core::refusal::Refusal;
use super::source::{self, Rows, copy_palette, copy_pixels, sourced};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, Flags, Offset};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;

mod lock;
mod pixels;

pub use lock::{IWICBITMAPLOCK};
pub(crate) use lock::lock;
pub(super) use lock::{attach, unlock};
pub(super) use pixels::{carried, copied, discard, load, placed, rows};
use pixels::{grid, returned};

/// IWICBitmap。並びは wincodec.h の宣言の順。
pub static IWICBITMAP: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmap",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::Lock", lock)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::SetPalette", set_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::SetResolution", set_resolution)),
    ],
};

/// `this` のビットマップを、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: ビットマップでなければ `NotWicObject` で止まる
/// - 後: ビットマップを貸す @test(sake::guests wicbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Bitmap, End>)]
fn bitmap_mut<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c mut Bitmap, End> {
    if let Object::Bitmap(bitmap) = object_mut(ctx, api, this)? { Ok(bitmap) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// `this` のビットマップ。
///
/// # 契約
/// - 拒む: ビットマップでなければ `NotWicObject` で止まる
/// - 後: ビットマップを貸す @test(sake::guests wicbitmap::the_default_host_matches_windows)
fn bitmap_at<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Bitmap, End> {
    if let Object::Bitmap(bitmap) = object(ctx, api, this)? { Ok(bitmap) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// IWICBitmap::SetPalette。
///
/// # 契約
/// - 拒む: ビットマップでない物と、パレットでないポインタなら `End`
/// - 後: NULL は E_INVALIDARG。他はパレットの写しを持って S_OK (据え付けの間でもよい) @test(sake::guests wicpalette::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(crate) fn set_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, palette): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IWICBitmap::SetPalette";
    if let Some(source) = lazy::source_of(ctx, this.0) {
        return replied(lazy::fill(ctx, source, this.0, lazy::Use::SetPalette(palette.0)));
    }
    settled(palette_at(ctx, API, palette.0).and_then(|palette| {
        load(ctx, API, this.0)?;
        bitmap_mut(ctx, API, this.0)?.palette = Some(palette);
        Ok(())
    }))
}

/// IWICBitmap::SetResolution。
///
/// # 契約
/// - 拒む: ビットマップでない物なら `End`
/// - 後: どの値でも横と縦の解像度にして S_OK (据え付けの間でもよい) @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicwrap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Offset, Offset, Offset, Offset)) -> Result<Reply, End>)]
pub(crate) fn set_resolution(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, x0, x1, y0, y1): (ComObject, Offset, Offset, Offset, Offset)) -> Result<Reply, End> {
    const API: &str = "IWICBitmap::SetResolution";
    if let Some(source) = lazy::source_of(ctx, this.0) {
        return replied(lazy::fill(ctx, source, this.0, lazy::Use::Resolution([x0.0, x1.0, y0.0, y1.0])));
    }
    settled(load(ctx, API, this.0).and_then(|()| {
        bitmap_mut(ctx, API, this.0)?.resolution = [x0.0, x1.0, y0.0, y1.0];
        Ok(())
    }))
}
