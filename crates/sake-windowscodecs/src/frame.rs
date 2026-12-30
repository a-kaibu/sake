//! 絵のファイルの中の絵 (IWICBitmapFrameDecode)。
//!
//! 全て Windows 実機 (guest/wicframe.golden・guest/wicrooms.golden・guest/wicdecoder.golden・guest/wicpng.golden・guest/wicjpeg.golden) で測った。
//! - 画素は写すたびに読む。BMP は写す行だけ、PNG は初めと上の行へ戻るときに画素の全て、GIF と JPEG は上の行へ戻るときに初めから読み直し、
//!   流れの位置と最後のエラーに見える ([`caught_up`])。
//! - 縦に粗い部品を持つ JPEG は、行を飛ばして写すと前の行が見えることがある ([`Progress::seen`]、guest/wicskip.golden)。
//! - 読み直す所の流れの中身が、作ったときと違えば止まる。
//! - 4096 バイトを超える GIF と JPEG の途中までの写しは、どこまで読んだかを測っていないので、流れの位置を読み手だけが知る所にする。

use super::objects::creating;
use sake_windowscodecs_core::metadata::creating as creations;
use sake_num::{Absent, OrAbsent};
use std::rc::Rc;

use sake_image::{Close, Container, Picture, Reading, Reads, Rect, Shrink};

pub(super) use sake_windowscodecs_core::source::picture;
use sake_windowscodecs_core::source as table;
use super::flow::Tap;
use super::Windowscodecs;
use sake_windowscodecs_core::relay::Relay;
use sake_windowscodecs_core::source::calls as sourcing;
use super::decoder::decoders;
use sake_windowscodecs_core::decoder::calls;
use super::cases::WindowscodecsCase;
use super::decoder::{Decoding, faulted};
use super::flow;
use super::objects::{Halt, Object, object, object_mut, release, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::grid::{column, lines};
use sake_windowscodecs_core::seek::Stretch;
use super::source::{self, Rows, copy_palette, copy_pixels, sourced};
use sake::end::End;
use sake::guest::{len32, len64};
use sake::win::api::{Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::ole32::flow::Spot;
use sake::win::state;

use sake_windowscodecs_core::decoder::state::{Progress, Turn, turn_of};
mod decoding;
mod position;

pub(super) use decoding::{drawn, scanned, settle};
use decoding::{caught_up, shrunk};
pub(super) use position::{again, held};
use position::{adrift, unmoved, went_on};

/// IWICBitmapFrameDecode。並びは wincodec.h の宣言の順。
pub static IWICBITMAPFRAMEDECODE: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapFrameDecode",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", step(sourced) Relay<sourcing::GetSize>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", step(sourced) Relay<sourcing::GetPixelFormat>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", step(sourced) Relay<sourcing::GetResolution>)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetMetadataQueryReader", step(creating) creations::FrameReader)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetColorContexts", pure(decoders) calls::get_frame_color_contexts)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetThumbnail", pure(decoders) calls::get_frame_thumbnail)),
    ],
};

/// GIF と JPEG を一度に読むバイト数。
const BLOCK: usize = 4096;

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

/// 番地 `this` が JPEG の絵か。
///
/// # 契約
/// - 後: JPEG のデコーダーの絵なら真 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(super) fn is_jpeg(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    matches!(ctx.dll().objects.kind_ref(this), Some(Object::Decoder(decoding)) if decoding.file.container == Container::Jpeg)
}

/// 番地 `this` が、絵を縮めながら読む物 (IWICBitmapSourceTransform) に答える絵か。
///
/// # 契約
/// - 後: JPEG と PNG の絵なら真。縮めるのは JPEG だけで、PNG は元の大きさだけを渡す @test(sake::guests wicweave::the_default_host_matches_windows)
pub(super) fn transforms(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    matches!(ctx.dll().objects.kind_ref(this), Some(Object::Decoder(decoding)) if matches!(decoding.file.container, Container::Jpeg | Container::Png))
}

/// 絵の矩形の画素を読む。流れの位置と最後のエラーは Windows の読み手と同じに変わる。
///
/// # 契約
/// - 前: `rect` は `shrink` に縮めた絵に収まる空でない矩形。縮めるのは JPEG だけ @caller
/// - 拒む: 画素の壊れたファイルは [`faulted`]。流れの中身が変わっていれば `ChangedFile`、ゲームの流れのデコーダーは `ForeignStream` で止まる
/// - 後: 詰めた行の画素 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicpng::the_default_host_matches_windows) @test(sake::guests wicshrink::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect, Shrink) -> Result<Rows, Halt>)]
pub(super) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect, shrink: Shrink) -> Result<Rows, Halt> {
    // ゲームの流れのデコーダーは見出ししか持たないので、画素は写さない。
    if matches!(framed(ctx, api, this)?.0.tap, Tap::Guest(_)) {
        return Err(unsupported(api, WindowscodecsCase::ForeignStream).into());
    }
    let small = if shrink == Shrink::Whole { None } else { Some(shrunk(ctx, api, this, shrink)?) };
    let whole = shot(ctx, api, this)?;
    let shown = small.as_deref().absent(Absent::Omitted, whole);
    let (reads, below) = (shown.reads, lines(rect).end == shown.size.height);
    let seen = caught_up(ctx, api, this, (rect, shrink), (reads, below))?;
    drawn(match &small {
        Some(small) => small,
        None => shot(ctx, api, this)?,
    }, rect, &seen)
}

