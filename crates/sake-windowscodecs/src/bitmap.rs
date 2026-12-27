//! IWICBitmap とその据え付け (IWICBitmapLock)。
//!
//! 全て Windows 実機 (guest/wicbitmap.golden・guest/wicedge.golden・guest/wicwrap.golden) で測った。
//! - 画素はプロセスのヒープのブロックに持つ。CreateBitmapFromSource の作り方で、源を初めて使うときに全て写すもの
//!   ([`Pixels::Pending`]) と、写さずに毎回源を読むもの ([`Pixels::View`]) もある。
//! - 書く据え付けは一つだけで、その間は CopyPixels も断る。ただし [`Pixels::View`] の CopyPixels は源を読むので断らない。
//! - 始まりがバイトの途中の据え付けと [`Pixels::View`] の据え付けは別のブロックに写しを作る。書く据え付けなら、外すときに
//!   ビットマップの画素へ書き戻す ([`Pixels::View`] の書き込みは捨てる)。
//! - WICCreateBitmapFromSection のビットマップ ([`Pixels::Section`]) は、共有メモリの読むだけの見え方を画素にする。

use sake_save::Save;
use sake_image::{Format, Palette, Rect, Size};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::format::guid_of;
use super::foreign::{lazy, view};
use super::loads;
use super::needs;
use super::objects::{Halt, Object, add_ref, drop_reference, given, made, object, object_mut, palette_at, query_interface, read_many, release, replied, retain, settled, write};
use sake_windowscodecs_core::buffer::{Lines, aligned};
use sake_windowscodecs_core::grid::{Grid, column, end_column, lines};
use sake_windowscodecs_core::lock::{Access, Locks};
use sake_windowscodecs_core::rect::inside;
use sake_windowscodecs_core::refusal::Refusal;
use super::source::{self, Rows, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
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
pub(crate) use lock::{Lock, lock};
pub(super) use lock::{attach, unlock};
pub(super) use pixels::{carried, copied, discard, held, load, placed, rows};
use pixels::{grid, returned};

/// IWICBitmap。並びは wincodec.h の宣言の順。
pub static IWICBITMAP: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmap",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", get_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::Lock", lock)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::SetPalette", set_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmap::SetResolution", set_resolution)),
    ],
};

/// ヒープのブロックに並べた画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// ブロックの先頭。
    #[save(1)]
    pub at: u32,
    /// 行の幅。
    #[save(2)]
    pub stride: u32,
}

/// ビットマップの画素の在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Pixels {
    /// 自分のブロック。
    #[save(1)]
    Held(#[save(1)] Held),
    /// 初めて使うときに全て写す源 (参照を一つ持つ)。
    #[save(2)]
    Pending(#[save(1)] u32),
    /// 毎回読む源 (参照を一つ持つ)。
    #[save(3)]
    View(#[save(1)] u32),
    /// 共有メモリの見え方の中 (読むだけ)。
    #[save(4)]
    Section {
        /// 画素。
        #[save(1)]
        held: Held,
        /// 見え方の先頭。
        #[save(2)]
        view: u32,
    },
    /// ゲストの作った源を毎回読む (源の参照を一つ持つ)。
    #[save(9)]
    Guest(#[save(1)] u32),
}

/// ビットマップ。
#[derive(Clone, Debug, Save)]
pub(crate) struct Bitmap {
    /// 大きさ。
    #[save(1)]
    pub(super) size: Size,
    /// 画素の形式。
    #[save(2)]
    pub(super) format: Format,
    /// 横と縦の解像度 (double の小さい桁の語から)。
    #[save(3)]
    pub(super) resolution: [u32; 4],
    /// パレット。
    #[save(4)]
    pub(super) palette: Option<Palette>,
    /// 今の据え付け。
    #[save(5)]
    pub(super) locks: Locks,
    /// 画素の在りか。
    #[save(6)]
    pub(super) pixels: Pixels,
}

impl Bitmap {
    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: 源を持つビットマップならその一つ @test(sake::guests wicwrap::the_default_host_matches_windows)
    pub(super) fn holds(&self) -> Vec<u32> {
        match self.pixels {
            // ゲストの作った源への参照は、Release がゲストを呼んで返す。
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Guest(_) => Vec::new(),
            Pixels::Pending(source) | Pixels::View(source) => vec![source],
        }
    }

    /// ゲストの作った源を毎回読むなら、その源。
    ///
    /// # 契約
    /// - 後: 他の在りかは `None` @test(sake::guests wicview::the_default_host_matches_windows)
    pub(super) const fn guest(&self) -> Option<u32> {
        match self.pixels {
            Pixels::Guest(source) => Some(source),
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::View(_) => None,
        }
    }

    /// CopyPixels ができるか。
    ///
    /// # 契約
    /// - 拒む: 書く据え付けの間は `AlreadyLocked`
    /// - 後: 読むだけの据え付けの間もできる @test(sake::guests wicbitmap::the_default_host_matches_windows)
    pub(super) const fn readable(&self) -> Result<(), Refusal> {
        match self.locks {
            Locks::Free | Locks::Shared(_) => Ok(()),
            Locks::Exclusive => Err(Refusal::AlreadyLocked),
        }
    }
}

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
