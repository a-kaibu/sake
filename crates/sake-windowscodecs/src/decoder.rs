//! 絵のファイルのデコーダー (IWICBitmapDecoder)。絵 (IWICBitmapFrameDecode) は [`super::frame`]。
//!
//! 全て Windows 実機 (guest/wicdecoder.golden・guest/wicframe.golden・guest/wicheld.golden・guest/wicpng.golden・guest/wicjpeg.golden) で測った。
//! - ファイルは流れの今の位置から始まる。BMP と GIF だけは流れの先頭から始まらなければ断る。断るときは位置を戻す。
//! - 絵は同じ番目なら同じポインタで、デコーダーと絵は参照の数を共にする。デコーダーを離しても、絵が生きていれば流れを持ち続ける。
//! - 初めてデコーダーを探す呼び出しは (部品の表を全て読んだ後でなければ) 最後のエラーを 0 にし、初めて作れた GIF は 203 にする。
//!
//! ファイルは作るときに全て読んで覚える。Windows が後から読み直す所では流れをもう一度読み、違っていれば止まる ([`super::frame`])。

use sake_windowscodecs_core::incoming::scan::Stream;
use sake_save::Save;
use sake_ordered::BTreeMap;
use std::rc::Rc;

use sake_image::{Container, Fault, File, Unread};

mod frames;

use super::cases::WindowscodecsCase;
use super::flow::{self, Flow, Tap};
use super::loads;
use super::objects::{Face, Halt, Object, given, made, object, release, set_palette_at, settled, write, counting};
use sake_windowscodecs_core::object::calls as unknown;
use super::reader;
use super::hresult::code;
use super::incoming;
use super::needs;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::seek::{Part, Stretch};
use super::{Listed, Windowscodecs};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::companions::Deed;
use sake::win::ole32::com::{Interface, S_OK, Slot, guid};
use sake::win::ole32::flow::Spot;
use sake::win::state;

mod streams;
mod methods;

pub(super) use streams::{discard, file_flow, from_file, from_stream, of_stream, searched};
use methods::{copy_whole_palette, get_file_metadata};
pub(super) use methods::decoders;
use sake_windowscodecs_core::decoder::calls;
pub(crate) use sake_windowscodecs_core::decoder::state::Decoding;

/// IWICBitmapDecoder。並びは wincodec.h の宣言の順。
pub static IWICBITMAPDECODER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapDecoder",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Missing("IWICBitmapDecoder::QueryCapability"),
        Slot::Missing("IWICBitmapDecoder::Initialize"),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetContainerFormat", pure(decoders) calls::get_container_format)),
        Slot::Missing("IWICBitmapDecoder::GetDecoderInfo"),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::CopyPalette", copy_whole_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetMetadataQueryReader", get_file_metadata)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetPreview", pure(decoders) calls::get_preview)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetColorContexts", pure(decoders) calls::get_color_contexts)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetThumbnail", pure(decoders) calls::get_thumbnail)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetFrameCount", frames::get_frame_count)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetFrame", frames::get_frame)),
    ],
};

/// これまでに探したデコーダー。最後のエラーを変えるのは初めだけ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Sought {
    /// 流れからデコーダーを探した。
    any: bool,
}

/// PNG の画素を広げる置き場の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Rooms {
    /// 今ある数。
    live: u32,
    /// 今までで一番多かった数。
    most: u32,
}

impl Rooms {
    /// 置き場を一つ取り、今までで一番多くなったか (ヒープが伸びる)。
    ///
    /// # 契約
    /// - 後: 今ある数が一つ増え、一番多かった数は今ある数以上 @kani(wic_rooms_grow_only_past_the_most)
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    pub(super) const fn take(&mut self) -> bool {
        self.live = self.live.saturating_add(1);
        let grown = self.live > self.most;
        if grown {
            self.most = self.live;
        }
        grown
    }

    /// 置き場を一つ返す。
    ///
    /// # 契約
    /// - 後: 今ある数が一つ減り、一番多かった数は変えない @kani(wic_rooms_grow_only_past_the_most)
    #[flux_rs::spec(fn(&mut Self))]
    pub(super) const fn give(&mut self) {
        self.live = self.live.saturating_sub(1);
    }
}

/// 読めないファイルの答え。
///
/// # 契約
/// - 後: Windows の答え @test(sake::guests wicpng::the_default_host_matches_windows) @kani(wic_faults_are_failures)
pub(super) const fn faulted(fault: Fault) -> Refusal {
    match fault {
        Fault::Unknown => Refusal::ComponentNotFound,
        Fault::Header => Refusal::UnknownImage,
        Fault::Empty => Refusal::BadHeader,
        Fault::Short => Refusal::StreamRead,
        Fault::Pixels => Refusal::BadImage,
        Fault::Argument => Refusal::InvalidArgument,
        Fault::Overflow => Refusal::ValueOverflow,
        Fault::Memory => Refusal::OutOfMemory,
        Fault::Nothing => Refusal::FrameMissing,
        Fault::Range => Refusal::ValueOutOfRange,
    }
}

/// `base` から始まる中身 `data` のファイル。
///
/// # 契約
/// - 拒む: 読めないファイルは [`faulted`]、先頭から始まらない BMP は `UnknownImage`、GIF は `BadHeader`。読み方を測っていない作りは `UnmeasuredFile` で止まる
/// - 後: 読んだファイル @test(sake::guests wicdecoder::the_default_host_matches_windows)
fn parsed(api: &'static str, base: u64, data: &[u8]) -> Result<File, Halt> {
    let read = File::read(data);
    if base != 0 && !matches!(read, Err(Unread::Fault(Fault::Unknown))) {
        if data.starts_with(b"BM") {
            return Err(Refusal::UnknownImage.into());
        }
        if data.starts_with(b"GIF") {
            return Err(Refusal::BadHeader.into());
        }
    }
    match read {
        Ok(file) => Ok(file),
        Err(Unread::Fault(fault)) => Err(faulted(fault).into()),
        Err(Unread::Unmeasured) => Err(unsupported(api, WindowscodecsCase::UnmeasuredFile).into()),
    }
}

/// `this` のデコーダー (絵ではない)。
///
/// # 契約
/// - 拒む: デコーダーのポインタでなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態を貸す @test(sake::guests wicdecoder::the_default_host_matches_windows)
pub(super) fn decoding<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Decoding, End> {
    match (ctx.dll().objects.face_at(this), object(ctx, api, this)?) {
        (Some(Face::Decoder), Object::Decoder(decoding)) => Ok(decoding),
        _ => Err(unsupported(api, WindowscodecsCase::NotWicObject)),
    }
}

/// 入れ物の形式の GUID (GUID_ContainerFormatBmp など)。
///
/// # 契約
/// - 後: 入れ物ごとの違う GUID @kani(wic_containers_have_their_guids) @test(sake::guests wicdecoder::the_default_host_matches_windows)
pub(super) const fn container_guid(container: Container) -> [u8; 16] {
    match container {
        Container::Bmp => guid(0x0AF1D87E_FCFE_4188_BDEB_A7906471CBE3),
        Container::Png => guid(0x1B7CFAF4_713F_473C_BBCD_6137425FAEAF),
        Container::Gif => guid(0x1F8A5601_7D4D_4CBD_9C82_1BC8D4EEB9A5),
        Container::Jpeg => guid(0x19E4A5AA_5662_4FC5_A0C0_1758028E1057),
    }
}

#[cfg(kani)]
mod proofs;
