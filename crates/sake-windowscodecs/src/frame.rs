//! 絵のファイルの中の絵 (IWICBitmapFrameDecode)。
//!
//! 全て Windows 実機 (guest/wicframe.golden・guest/wicrooms.golden・guest/wicdecoder.golden・guest/wicpng.golden・guest/wicjpeg.golden) で測った。
//! - 画素の読み方と流れの読み直しは core の [`sake_windowscodecs_core::frame`]。

use sake_windowscodecs_core::object::releasing;
use super::objects::creating;
use sake_windowscodecs_core::metadata::creating as creations;

use sake_image::{Picture, Rect, Shrink};

pub(super) use sake_windowscodecs_core::source::picture;
use sake_windowscodecs_core::source as table;
use super::flow::Tap;
use super::Windowscodecs;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::source::calls as sourcing;
use super::decoder::decoders;
use sake_windowscodecs_core::decoder::calls;
use super::cases::WindowscodecsCase;
use super::decoder::Decoding;
use super::flow;
use super::objects::{Halt, Object, object, object_mut, releasing, counting};
use sake_windowscodecs_core::object::calls as unknown;
use super::source::{Rows, CopyPalette, CopyPixels, sourced};
use sake::end::End;
use sake::win::api::{Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::ole32::flow::Spot;
use sake::win::state;

mod decoding;

pub(super) use decoding::{again, drawn, held, rows, scanned, settle};

/// IWICBitmapFrameDecode。並びは wincodec.h の宣言の順。
pub static IWICBITMAPFRAMEDECODE: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapFrameDecode",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", step(counting) CopyPalette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", step(counting) CopyPixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetMetadataQueryReader", step(creating) creations::FrameReader)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetColorContexts", pure(decoders) calls::get_frame_color_contexts)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetThumbnail", pure(decoders) calls::get_frame_thumbnail)),
    ],
};

/// `this` の絵のデコーダーと番目。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態と絵の番目 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn framed<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(&'c Decoding, u32), End> {
    table::framed(&ctx.dll().objects, this).map_err(|_| unsupported(api, WindowscodecsCase::NotWicObject))
}

/// `this` の絵。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `NotWicObject` で止まる
/// - 後: 絵 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn shot<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Picture, End> {
    let (decoding, number) = framed(ctx, api, this)?;
    picture(decoding, number).ok_or(state("デコーダーの絵"))
}
