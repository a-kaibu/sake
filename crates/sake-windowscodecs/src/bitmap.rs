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
use sake_windowscodecs_core::bitmap::calls;
use sake_save::Save;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_windowscodecs_core::source::calls as sourcing;
use super::cases::WindowscodecsCase;
use super::format::guid_of;
use super::foreign::lazy;
use super::loads;
use super::needs;
use super::objects::{Halt, Object, drop_reference, made, object, object_mut, read_many, releasing, replied, write, counting, carried as carried_on};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::buffer::aligned;
use sake_windowscodecs_core::grid::{Grid, column, end_column, lines};
use sake_windowscodecs_core::lock::Locks;
use sake_windowscodecs_core::refusal::Refusal;
use super::source::{self, Rows, CopyPalette, copy_pixels, copying, sourced};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, Flags};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;

mod lock;
mod pixels;

pub use lock::{IWICBITMAPLOCK};
pub(crate) use lock::lock_filled;
pub(super) use lock::unlock;
use lock::locking;
use sake_windowscodecs_core::bitmap::calls::locking::LockBitmap;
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
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", step(copying) CopyPalette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::Lock", step(locking) LockBitmap)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::SetPalette", step(changing) calls::SetPalette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::SetResolution", step(changing) calls::SetResolution)),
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

/// 解像度とパレットを入れる方法の借りる状態。
pub(crate) fn changing<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    calls::State { objects: &mut ctx.dll_mut().objects }
}

impl Carry<Windowscodecs> for calls::Wanted {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Self::Fill { this, source, change } => Ok(Carried::Later(replied(lazy::fill(ctx, source, this, lazy::Use::Change(change)))?)),
            Self::Load { this } => {
                let loaded = load(ctx, keep.api(), this);
                carried_on(loaded, keep)
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("ビットマップの画素を写す頼みは後から届かない"))
    }
}
