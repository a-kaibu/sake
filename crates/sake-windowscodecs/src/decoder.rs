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

use sake_image::{Container, Fault, File, Picture, Shrink, Unread};

use super::incoming::copy::Idat;
use super::cases::WindowscodecsCase;
use super::flow::{self, Flow, Tap};
use super::frame::{Progress, Scanned};
use super::loads;
use super::objects::{Face, Halt, Object, add_ref, given, made, object, query_interface, release, retain, set_palette_at, settled, write};
use super::reader::{self, Asked};
use super::hresult::code;
use super::incoming;
use super::needs;
use sake_windowscodecs_core::refusal::Refusal;
use sake_windowscodecs_core::seek::{Part, Stretch};
use super::{Listed, Windowscodecs};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, DataLength, Index};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::companions::Deed;
use sake::win::ole32::com::{Interface, S_OK, Slot, guid};
use sake::win::ole32::flow::Spot;
use sake::win::state;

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
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetFrameCount", get_frame_count)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapDecoder::GetFrame", get_frame)),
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (あふれれば止まったまま)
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも (0 なら 0 のまま)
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
}

impl Decoding {
    /// `iid` に、ほかの物と違う答え方をするか。
    ///
    /// # 契約
    /// - 拒む: GIF のデコーダーの絵の IID と、BMP でない絵の塊と変換の IID は `UnmeasuredInterface`
    /// - 後: 答えないと測った IID なら真 @kani(wic_blocks_are_refused) @test(sake::guests wicdecoder::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
    pub(super) fn denies(&self, frame: bool, iid: [u8; 16]) -> Result<bool, WindowscodecsCase> {
        denied(self.file.container, frame, iid)
    }
}

/// IID_IWICBitmapFrameDecode。
pub(super) const IID_FRAME: [u8; 16] = guid(0x3B16_811B, 0x6A43, 0x4EC9, [0xA8, 0x13, 0x3D, 0x93, 0x0C, 0x13, 0xB9, 0x40]);
/// IID_IWICMetadataBlockReader。
const IID_BLOCKS: [u8; 16] = guid(0xFEAA_2A8D, 0xB3F3, 0x43E4, [0xB2, 0x5C, 0xD1, 0xDE, 0x99, 0x0A, 0x1A, 0xE1]);
/// IID_IWICBitmapSourceTransform。
const IID_TRANSFORM: [u8; 16] = guid(0x3B16_811B, 0x6A43, 0x4EC9, [0xB7, 0x13, 0x3D, 0x5A, 0x0C, 0x13, 0xB9, 0x40]);

/// 入れ物 `container` のデコーダーか絵 (`frame`) が、`iid` に答えないと測ったか。
///
/// # 契約
/// - 拒む: GIF のデコーダーの絵・塊・変換の IID と、BMP でない絵の塊と変換の IID は `UnmeasuredInterface`
/// - 後: 塊と変換の IID で、答えないと測ったものなら真。ほかの IID は偽 @kani(wic_blocks_are_refused) @test(sake::guests wicdecoder::the_default_host_matches_windows)
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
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
///
/// 篩型で絞らない: 列挙の値だけ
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
///
/// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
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

/// デコーダーを探した。初めてで、部品の表を全ては読んでいなければ、最後のエラーは 0。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 探した跡が残る @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 引数は無い
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<(), End>)]
pub(super) fn searched(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<(), End> {
    if !ctx.dll().sought.any && ctx.dll().listed != Listed::Everything {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    ctx.dll_mut().sought.any = true;
    Ok(())
}

/// ゲームの流れ `stream` の位置 `base` から読み終えた見出し `data` のデコーダー。流れの参照は持っているものとする。
///
/// # 契約
/// - 拒む: 読み手の番号が尽きれば `Limit`
/// - 後: 画素を持たないデコーダー @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 流れはどの値でも (番号として持つだけ)
pub(super) fn of_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, stream: u32, (base, idat, scan): (u64, Option<Idat>, Option<Stream>), data: Rc<[u8]>, file: File) -> Result<Decoding, End> {
    let reader = ctx.dll().next_reader;
    ctx.dll_mut().next_reader = reader.checked_add(1).ok_or(End::Limit(kome::Resource::Objects))?;
    Ok(Decoding { tap: Tap::Guest(stream), base, data, file: Rc::new(file), left: Spot::At(0), reader, copied: BTreeMap::new(), roomy: false, shrunk: Vec::new(), profiled: false, asked: BTreeMap::new(), handled: false, scanned: Scanned::Upto(1), idat, scan })
}

/// 流れ `tap` の今の位置から始まるファイルのデコーダーを作る。流れの参照は増やさない。
///
/// # 契約
/// - 拒む: 初期化の前の流れは `NotInitialized`、ほかは [`parsed`] と同じで、流れの位置は元に戻る
/// - 後: デコーダーの状態。流れの位置は見出しを読み終えた所 @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
///
/// 篩型で絞らない: 流れはどれでも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap) -> Result<Decoding, Halt>)]
fn opened(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<Decoding, Halt> {
    let base = flow::spot(ctx, api, tap)?.known().ok_or(unsupported(api, WindowscodecsCase::AdriftStream))?;
    let whole = flow::extent(ctx, api, tap)?.0;
    let left = Part { at: base, size: whole, present: whole }.left();
    let data = flow::pull(ctx, api, tap, u32::try_from(left).map_err(|_| End::Limit(kome::Resource::HostMemory))?)?;
    flow::placed_at(ctx, api, tap, base)?;
    let file = parsed(api, base, &data);
    searched(ctx)?;
    // GIF の読み手は、読めないファイルでも名乗りで選ばれて動く。
    if data.starts_with(b"GIF8") {
        loads::automation(ctx, Deed::ImagingGif)?;
    }
    // 探し終えた後にも流れを読むので、読むと最後のエラーを変える流れなら変わる。
    flow::pull(ctx, api, tap, 1)?;
    flow::placed_at(ctx, api, tap, base)?;
    let file = file?;
    let reader = ctx.dll().next_reader;
    ctx.dll_mut().next_reader = reader.checked_add(1).ok_or(End::Limit(kome::Resource::Objects))?;
    match file.rest {
        Some(rest) => flow::placed_at(ctx, api, tap, Stretch { start: base, size: u64::MAX }.position(rest))?,
        None => flow::cast_off(ctx, api, tap, reader)?,
    }
    let left = flow::spot(ctx, api, tap)?;
    Ok(Decoding { tap, base, data: Rc::from(data), file: Rc::new(file), left, reader, copied: BTreeMap::new(), roomy: false, shrunk: Vec::new(), profiled: false, asked: BTreeMap::new(), handled: false, scanned: Scanned::Upto(1), idat: None, scan: None })
}

/// IWICImagingFactory::CreateDecoderFromStream の中身。`on_load` は WICDecodeMetadataCacheOnLoad。
///
/// # 契約
/// - 拒む: 流れか出力先の NULL は E_INVALIDARG。ほかは [`opened`] と同じ
/// - 後: 出力先に、流れの参照を一つ持つ新しいデコーダー。ゲームの流れは方法を呼ぶ @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, bool) -> Result<Reply, Halt>)]
pub(super) fn from_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, out: Va, on_load: bool) -> Result<Reply, Halt> {
    given(out)?;
    given(Va::new(stream))?;
    if ctx.dll().objects.kind_ref(stream).is_none() && !needs::is_outer(ctx, stream) {
        return incoming::begin(ctx, stream, out, on_load);
    }
    let tap = flow::tap(ctx, api, stream)?;
    let decoding = opened(ctx, api, tap)?;
    if on_load {
        loaded(ctx, &decoding);
    }
    flow::keep(ctx, api, tap)?;
    super::objects::hand_out(ctx, Object::Decoder(Box::new(decoding)), out)?;
    Ok(Reply::Return(S_OK))
}

/// WICDecodeMetadataCacheOnLoad で読んだ後の、次の名乗りの大きさ。
///
/// # 契約
/// - 後: [`sake_windowscodecs_core::incoming::sniffing::Sniffing::loaded`] の答え @test(sake::guests wicincoming::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: デコーダーはどれでも
fn loaded(ctx: &mut Ctx<'_, '_, Windowscodecs>, decoding: &Decoding) {
    let sniffing = ctx.dll().sniffing.loaded(&decoding.data);
    ctx.dll_mut().sniffing = sniffing;
}

/// 読み終えたファイルの流れ `number` のデコーダーを作り、出力先へ書く。流れの参照はデコーダーへ渡し、作れなければ返す。
///
/// # 契約
/// - 拒む: 書けない出力先は `UnwritableOut` で止まる
/// - 後: 答えの HRESULT。断るときはファイルを閉じ、出力先は触らない @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Va, bool) -> Result<u32, End>)]
pub(super) fn from_file(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, number: u32, out: Va, on_load: bool) -> Result<u32, End> {
    let tap = Tap::Inner(number);
    match opened(ctx, api, tap) {
        Ok(decoding) => {
            if on_load {
                loaded(ctx, &decoding);
            }
            let addr = made(ctx, Object::Decoder(Box::new(decoding)))?;
            match write(ctx, out, &addr.to_le_bytes()) {
                Ok(()) => Ok(S_OK),
                Err(Halt::Answer(_)) => Err(unsupported(api, WindowscodecsCase::UnwritableOut)),
                Err(Halt::End(end)) => Err(end),
            }
        }
        Err(Halt::Answer(Reply::Return(code))) => {
            flow::loosen(ctx, api, tap)?;
            Ok(code)
        }
        Err(Halt::Answer(_)) => Err(state("ファイルの流れを読めない")),
        Err(Halt::End(end)) => Err(end),
    }
}

/// 読み終えたファイルの、参照が一つの新しい流れ。
///
/// # 契約
/// - 拒む: 流れの番号が尽きれば `Limit`
/// - 後: 先頭に居るファイルの流れの番号 @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: dll
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 中身はどのバイト列でも (持つだけ)
#[flux_rs::spec(fn(&mut Windowscodecs, flow::Held) -> Result<u32, End>)]
pub(super) fn file_flow(dll: &mut Windowscodecs, held: flow::Held) -> Result<u32, End> {
    let number = flow::opened_flow(dll, Flow::File(Spot::At(0)))?;
    dll.held.insert(number, held);
    Ok(number)
}

/// デコーダーを消した後の片付け: 流れと置き場を返す。
///
/// # 契約
/// - 拒む: 流れが表に無ければ `End`
/// - 後: 流れの参照が一つ減る。ほかの物の参照を減らすなら、その番地 @test(sake::guests wicheld::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置き場を返した後で流れの参照を減らす途中で止まる
///
/// 篩型で絞らない: デコーダーはどれでも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, &Decoding) -> Result<Option<u32>, End>)]
pub(super) fn discard(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, decoding: &Decoding) -> Result<Option<u32>, End> {
    if decoding.roomy {
        ctx.dll_mut().rooms.give();
    }
    flow::loosen(ctx, api, decoding.tap)
}

/// `this` のデコーダー (絵ではない)。
///
/// # 契約
/// - 拒む: デコーダーのポインタでなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態を貸す @test(sake::guests wicdecoder::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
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
///
/// 篩型で絞らない: 列挙の値だけ
pub(super) const fn container_guid(container: Container) -> [u8; 16] {
    match container {
        Container::Bmp => guid(0x0AF1_D87E, 0xFCFE, 0x4188, [0xBD, 0xEB, 0xA7, 0x90, 0x64, 0x71, 0xCB, 0xE3]),
        Container::Png => guid(0x1B7C_FAF4, 0x713F, 0x473C, [0xBB, 0xCD, 0x61, 0x37, 0x42, 0x5F, 0xAE, 0xAF]),
        Container::Gif => guid(0x1F8A_5601, 0x7D4D, 0x4CBD, [0x9C, 0x82, 0x1B, 0xC8, 0xD4, 0xEE, 0xB9, 0xA5]),
        Container::Jpeg => guid(0x19E4_A5AA, 0x5662, 0x4FC5, [0xA0, 0xC0, 0x17, 0x58, 0x02, 0x8E, 0x10, 0x57]),
    }
}

/// IWICBitmapDecoder::GetContainerFormat。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は入れ物の形式の GUID を書いて S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @kani(wic_containers_have_their_guids)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_container_format(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let container = decoding(ctx, "IWICBitmapDecoder::GetContainerFormat", this.0)?.file.container;
    settled(given(out).and_then(|()| write(ctx, out, &container_guid(container))))
}

/// IWICBitmapDecoder::CopyPalette。
///
/// # 契約
/// - 拒む: デコーダーでない物と、パレットでないポインタなら `End`
/// - 後: GIF のほかは引数を見ずに PALETTEUNAVAILABLE。GIF はパレットの NULL が E_INVALIDARG で、他はパレットの中身をファイルのパレットにして S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — パレットへ書くために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn copy_whole_palette(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapDecoder::CopyPalette";
    let file = Rc::clone(&decoding(ctx, API, this.0)?.file);
    let Some(palette) = file.palette.clone() else { return Ok(Reply::Return(code(Refusal::PaletteUnavailable))) };
    settled(given(out).and_then(|()| set_palette_at(ctx, API, out.get(), palette)))
}

/// IWICBitmapDecoder::GetPreview。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`
/// - 後: どの入れ物も持たないので、引数を見ずに UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_preview(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, _): (ComObject, Va)) -> Result<Reply, End> {
    decoding(ctx, "IWICBitmapDecoder::GetPreview", this.0)?;
    Ok(Reply::Return(code(Refusal::UnsupportedOperation)))
}

/// IWICBitmapDecoder::GetColorContexts。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`
/// - 後: どの入れ物も持たないので、引数を見ずに UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_file_contexts(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, ..): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    decoding(ctx, "IWICBitmapDecoder::GetColorContexts", this.0)?;
    Ok(Reply::Return(code(Refusal::UnsupportedOperation)))
}

/// IWICBitmapDecoder::GetThumbnail。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`
/// - 後: どの入れ物も持たないので、引数を見ずに CODECNOTHUMBNAIL @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_file_thumbnail(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, _): (ComObject, Va)) -> Result<Reply, End> {
    decoding(ctx, "IWICBitmapDecoder::GetThumbnail", this.0)?;
    Ok(Reply::Return(code(Refusal::NoThumbnail)))
}

/// IWICBitmapDecoder::GetFrameCount。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は絵の数を書いて S_OK。GIF は終わりまで流れを読み進める @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_frame_count(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapDecoder::GetFrameCount";
    let count = u32::try_from(decoding(ctx, API, this.0)?.file.pictures.len()).map_err(|_| state("絵の数"))?;
    settled(given(out).and_then(|()| {
        super::frame::scanned(ctx, API, this.0, usize::MAX, true)?;
        write(ctx, out, &count.to_le_bytes())
    }))
}

/// IWICBitmapDecoder::GetFrame。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、無い番目は FRAMEMISSING (出力先は触らない)。他は番目ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 絵の区画を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Index, Va)) -> Result<Reply, End>)]
fn get_frame(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, number, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapDecoder::GetFrame";
    let known = super::frame::picture(decoding(ctx, API, this.0)?, number.0).is_some();
    settled(given(out).and_then(|()| {
        super::frame::scanned(ctx, API, this.0, host_len(number.0).saturating_add(1), false)?;
        if !known {
            return Err(Refusal::FrameMissing.into());
        }
        let addr = super::objects::shown(ctx, this.0, Face::Frame(number.0))?;
        write(ctx, out, &addr.to_le_bytes())?;
        retain(ctx, API, addr)?;
        Ok(())
    }))
}

/// IWICBitmapDecoder::GetMetadataQueryReader。
///
/// # 契約
/// - 拒む: デコーダーでない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、GIF のほかは UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_file_metadata(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapDecoder::GetMetadataQueryReader";
    let container = decoding(ctx, API, this.0)?.file.container;
    settled(given(out).and_then(|()| match container {
        Container::Gif => reader::from_picture(ctx, API, this.0, None, out),
        Container::Bmp | Container::Jpeg | Container::Png => Err(Refusal::UnsupportedOperation.into()),
    }))
}

#[cfg(kani)]
mod proofs;
