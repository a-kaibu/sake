//! 絵のファイルのデコーダー (IWICBitmapDecoder)。絵 (IWICBitmapFrameDecode) は [`super::frame`]。
//!
//! 全て Windows 実機 (guest/wicdecoder.golden・guest/wicframe.golden・guest/wicheld.golden・guest/wicpng.golden・guest/wicjpeg.golden) で測った。
//! - ファイルは流れの今の位置から始まる。BMP と GIF だけは流れの先頭から始まらなければ断る。断るときは位置を戻す。
//! - 絵は同じ番目なら同じポインタで、デコーダーと絵は参照の数を共にする。デコーダーを離しても、絵が生きていれば流れを持ち続ける。
//! - 初めてデコーダーを探す呼び出しは (部品の表を全て読んだ後でなければ) 最後のエラーを 0 にし、初めて作れた GIF は 203 にする。
//!
//! ファイルは作るときに全て読んで覚える。Windows が後から読み直す所では流れをもう一度読み、違っていれば止まる ([`super::frame`])。

use sake_windowscodecs_core::incoming::gif::animation::Animation;
use sake_windowscodecs_core::incoming::scan::Stream;
use sake_save::Save;
use sake_ordered::BTreeMap;
use std::rc::Rc;

use sake_image::{Container, Fault, File, Picture, Shrink, Unread};

mod frames;

use super::incoming::copy::Idat;
use super::cases::WindowscodecsCase;
use super::flow::{self, Flow, Tap};
use super::frame::{Progress, Scanned};
use super::loads;
use super::objects::{Face, Halt, Object, add_ref, given, made, object, query_interface, release, set_palette_at, settled, write};
use super::reader::{self, Asked};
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
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::companions::Deed;
use sake::win::ole32::com::{Interface, S_OK, Slot, guid};
use sake::win::ole32::flow::Spot;
use sake::win::state;

mod streams;
mod methods;

pub(super) use streams::{discard, file_flow, from_file, from_stream, of_stream, searched};
use methods::{copy_whole_palette, get_container_format, get_file_contexts, get_file_metadata, get_file_thumbnail, get_preview};

/// IWICBitmapDecoder。並びは wincodec.h の宣言の順。
pub static IWICBITMAPDECODER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapDecoder",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Missing("IWICBitmapDecoder::QueryCapability"),
        Slot::Missing("IWICBitmapDecoder::Initialize"),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetContainerFormat", get_container_format)),
        Slot::Missing("IWICBitmapDecoder::GetDecoderInfo"),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::CopyPalette", copy_whole_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetMetadataQueryReader", get_file_metadata)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetPreview", get_preview)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetColorContexts", get_file_contexts)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetThumbnail", get_file_thumbnail)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetFrameCount", frames::get_frame_count)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetFrame", frames::get_frame)),
    ],
};

/// これまでに探したデコーダー。最後のエラーを変えるのは初めだけ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Sought {
    /// 流れからデコーダーを探した。
    #[save(1)]
    any: bool,
}

/// PNG の画素を広げる置き場の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Rooms {
    /// 今ある数。
    #[save(1)]
    live: u32,
    /// 今までで一番多かった数。
    #[save(2)]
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

/// デコーダーとその絵。
#[derive(Debug, Save)]
pub(crate) struct Decoding {
    /// 読む流れ。参照を一つ持つ。
    #[save(1)]
    pub(super) tap: Tap,
    /// 流れの中の、ファイルの始まり。
    #[save(2)]
    pub(super) base: u64,
    /// ファイルの中身。
    #[save(3)]
    pub(super) data: Rc<[u8]>,
    /// 読んだファイル。
    #[save(4)]
    pub(super) file: Rc<File>,
    /// 読み終えた所の位置。
    #[save(5)]
    pub(super) left: Spot<u64>,
    /// 読み終えた所を表す番号。
    #[save(6)]
    pub(super) reader: u32,
    /// 絵ごとの、写し終えた行。まだ写していない絵は無い。
    #[save(7)]
    pub(super) copied: BTreeMap<u32, Progress>,
    /// PNG の画素を広げる置き場を取ったか。
    #[save(8)]
    pub(super) roomy: bool,
    /// 縮めて読んだ JPEG の絵。
    #[save(9)]
    pub(super) shrunk: Vec<(Shrink, Rc<Picture>)>,
    /// JPEG の色のプロファイルを探したか。
    #[save(10)]
    pub(super) profiled: bool,
    /// 絵の番目 (ファイルの全体は `None`) ごとの、メタデータを読んだところ。
    #[save(11)]
    pub(super) asked: BTreeMap<Option<u32>, Asked>,
    /// メタデータの塊を探したことがあるか。
    #[save(12)]
    pub(super) handled: bool,
    /// GIF の、読み進めた所。
    #[save(13)]
    pub(super) scanned: Scanned,
    /// ゲームの流れの PNG の、画素の読み具合。
    #[save(14, absent = None)]
    pub(super) idat: Option<Idat>,
    /// ゲームの流れの JPEG の、画素の読み具合。
    #[save(15, absent = None)]
    pub(super) scan: Option<Stream>,
    /// ゲームの流れの GIF の、最初の絵の読み具合。
    #[save(16, absent = None)]
    pub(super) animation: Option<Animation>,
}

impl Decoding {
    /// `iid` に、ほかの物と違う答え方をするか。
    ///
    /// # 契約
    /// - 拒む: GIF のデコーダーの絵の IID と、BMP でない絵の塊と変換の IID は `UnmeasuredInterface`
    /// - 後: 答えないと測った IID なら真 @kani(wic_blocks_are_refused) @test(sake::guests wicdecoder::the_default_host_matches_windows)
    pub(super) fn denies(&self, frame: bool, iid: [u8; 16]) -> Result<bool, WindowscodecsCase> {
        denied(self.file.container, frame, iid)
    }
}

/// IID_IWICBitmapFrameDecode。
pub(super) const IID_FRAME: [u8; 16] = guid(0x3B16811B_6A43_4EC9_A813_3D930C13B940);
/// IID_IWICMetadataBlockReader。
const IID_BLOCKS: [u8; 16] = guid(0xFEAA2A8D_B3F3_43E4_B25C_D1DE990A1AE1);
/// IID_IWICBitmapSourceTransform。
const IID_TRANSFORM: [u8; 16] = guid(0x3B16811B_6A43_4EC9_B713_3D5A0C13B940);

/// 入れ物 `container` のデコーダーか絵 (`frame`) が、`iid` に答えないと測ったか。
///
/// # 契約
/// - 拒む: GIF のデコーダーの絵・塊・変換の IID と、BMP でない絵の塊と変換の IID は `UnmeasuredInterface`
/// - 後: 塊と変換の IID で、答えないと測ったものなら真。ほかの IID は偽 @kani(wic_blocks_are_refused) @test(sake::guests wicdecoder::the_default_host_matches_windows)
const fn denied(container: Container, frame: bool, iid: [u8; 16]) -> Result<bool, WindowscodecsCase> {
    let other = match iid {
        IID_BLOCKS | IID_TRANSFORM => true,
        IID_FRAME => false,
        _ => return Ok(false),
    };
    let unmeasured = if frame { other && !matches!(container, Container::Bmp) } else { matches!(container, Container::Gif) };
    if unmeasured { Err(WindowscodecsCase::UnmeasuredInterface) } else { Ok(other) }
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
