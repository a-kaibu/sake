//! 絵のファイルのメタデータの読み手 (IWICMetadataQueryReader)。
//!
//! 全て Windows 実機 (guest/wicmeta.golden・guest/wicholds.golden・guest/wicmetaone.golden・guest/wicsteppng.golden・guest/wicstepjpeg.golden・
//! guest/wicstepgif.golden・guest/wicnames.golden・guest/wicnumbers.golden) で測った。
//! - 読み手は、デコーダーとその絵の参照を一つ持つ。塊の値は新しい読み手で、VARIANT には読み手の IUnknown を入れる。
//! - 居場所は、尋ねた名前をそのままつないだもの。
//! - 塊は初めて探したときに順に読み、最後のエラーと流れの位置に見える ([`stirred`])。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_ordered::BTreeSet;
use std::rc::Rc;

use sake_image::{Container, Entry, Found, Kind, Meta, Miss, Place, Value};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::decoder::{Decoding, container_guid, faulted};
use super::flow::Tap;
use super::frame;
use super::loads;
use super::names::Listing;
use super::needs;
use super::objects::{Face, Halt, Object, add_ref, given, hand_out, made, object, query_interface, release, retain, settled, shown, write};
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::companions::Deed;
use sake::win::ole32::com::{Interface, Slot, guid};
use sake::win::state;

#[cfg(kani)]
use naming::missed;
#[cfg(kani)]
use values::vector;

mod values;
mod naming;

pub(super) use values::{placed};
use values::{VT_UNKNOWN, get_enumerator, laid, variant};
use naming::named;

/// IID_IWICMetadataQueryReader。
pub(super) const IID_READER: [u8; 16] = guid(0x30989668_E1C9_4597_B395_458EEDB808DF);

/// IWICMetadataQueryReader。並びは wincodec.h の宣言の順。
pub static IWICMETADATAQUERYREADER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICMetadataQueryReader",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICMetadataQueryReader::GetContainerFormat", get_metadata_format)),
        Slot::Api(api!(Windowscodecs, "IWICMetadataQueryReader::GetLocation", get_location)),
        Slot::Api(api!(Windowscodecs, "IWICMetadataQueryReader::GetMetadataByName", get_metadata_by_name)),
        Slot::Api(api!(Windowscodecs, "IWICMetadataQueryReader::GetEnumerator", get_enumerator)),
    ],
};

/// 塊の並びの出どころ。
#[derive(Clone, Debug, Save)]
pub(super) struct Source {
    /// デコーダーか、その絵のポインタ。参照を一つ持つ。
    #[save(1)]
    pub(super) owner: u32,
    /// 絵の番目。ファイルの全体なら `None`。
    #[save(2)]
    pub(super) picture: Option<u32>,
    /// 塊の並び。
    #[save(3)]
    pub(super) meta: Rc<Meta>,
    /// 並びの全体か、その中の塊。
    #[save(4)]
    pub(super) place: Place,
}

/// メタデータの読み手。
#[derive(Clone, Debug, Save)]
pub(crate) struct MetaReader {
    /// 出どころ。
    #[save(1)]
    pub(super) source: Source,
    /// 居場所。全体なら空。
    #[save(2)]
    path: Vec<u16>,
}

/// 一つの塊の並びから、これまでに読んだところ。
#[derive(Clone, Debug, Save)]
pub(super) struct Asked {
    /// 塊の並び。
    #[save(1)]
    meta: Rc<Meta>,
    /// 中を開いた塊。
    #[save(2)]
    pub(super) opened: BTreeSet<Place>,
    /// 初めから読んだ塊の数。
    #[save(3)]
    pub(super) reached: usize,
    /// 塊を探して、流れを読み進めたか。
    #[save(4)]
    sought: bool,
}

/// 一つの問い合わせの間にしたこと。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Stir {
    /// 数か ANSI の文字列を読み替えた。
    pub(super) cleared: bool,
    /// 塊の名前を、登録されている名前から探した。
    pub(super) named: bool,
    /// 全体の並びから探したなら、読んだ塊の数。
    pub(super) reached: Option<usize>,
    /// 中を開いた塊。
    pub(super) opened: Vec<Place>,
    /// 名前を並べただけか。
    pub(super) listing: bool,
}

/// デコーダーか絵 `owner` の、新しい読み手。
///
/// # 契約
/// - 拒む: 塊の並びを持たない入れ物は UNSUPPORTEDOPERATION
/// - 後: 出力先に、参照 1 の読み手。`owner` の参照は一つ増える @test(sake::guests wicholds::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Option<u32>, Va) -> Result<(), Halt>)]
pub(super) fn from_picture(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, owner: u32, picture: Option<u32>, out: Va) -> Result<(), Halt> {
    let decoding = frame::settle(ctx, api, owner)?;
    if matches!(decoding.tap, Tap::Guest(_)) {
        return Err(unsupported(api, WindowscodecsCase::ForeignStream).into());
    }
    let meta = if let Some(asked) = decoding.asked.get(&picture) {
        Rc::clone(&asked.meta)
    } else {
        let read = Meta::read(&decoding.data, decoding.file.container, picture).ok_or(Refusal::UnsupportedOperation)?;
        let meta = Rc::new(read);
        decoding.asked.insert(picture, Asked { meta: Rc::clone(&meta), opened: BTreeSet::new(), reached: 0, sought: false });
        meta
    };
    retain(ctx, api, owner)?;
    // GIF は読み手を作るだけで塊の読み手を作る。
    if meta.container == Container::Gif {
        let sniffing = ctx.dll().sniffing.read();
        ctx.dll_mut().sniffing = sniffing;
    }
    hand_out(ctx, Object::Reader(MetaReader { source: Source { owner, picture, meta, place: Place::Whole }, path: Vec::new() }), out)
}

/// `source` の並びから、これまでに読んだところ。
///
/// # 契約
/// - 拒む: デコーダーが覚えていなければ `End`
/// - 後: 読んだところ @test(sake::guests wicmeta::the_default_host_matches_windows)
pub(super) fn asked<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, source: &Source) -> Result<&'c Asked, End> {
    frame::held(ctx, api, source.owner)?.asked.get(&source.picture).ok_or(state("メタデータの読み手のデコーダー"))
}

/// デコーダーの `picture` の並びから、これまでに読んだところを、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: デコーダーが覚えていなければ `End`
/// - 後: 読んだところを貸す @test(sake::guests wicmeta::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Decoding, Option<u32>) -> Result<&mut Asked, End>)]
fn asked_in(decoding: &mut Decoding, picture: Option<u32>) -> Result<&mut Asked, End> {
    decoding.asked.get_mut(&picture).ok_or(state("メタデータの読み手のデコーダー"))
}

/// 塊を探したり開いたりしたことを、最後のエラーと流れの位置に見せる。
///
/// # 契約
/// - 拒む: PNG の流れの中身が、作ったときと違えば `ChangedFile` で止まる
/// - 後: 最後のエラーが 0 になるのは、読み替えたとき・プロセスで初めて塊を読むか塊の名前を探したとき・iTXt を初めて読んだとき・JPEG の塊を初めて探したとき・量子化の表を初めて開いたとき。PNG の塊を初めて探すと、流れは最後に読んだ塊の頭の後へ動く @test(sake::guests wicsteppng::the_default_host_matches_windows) @test(sake::guests wicstepjpeg::the_default_host_matches_windows) @test(sake::guests wicstepgif::the_default_host_matches_windows) @test(sake::guests wicmetaone::the_default_host_matches_windows) @test(sake::guests wicbare::the_default_host_matches_windows) @test(sake::guests wiclisted::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, &Source, Stir) -> Result<(), Halt>)]
pub(super) fn stirred(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, source: &Source, stir: Stir) -> Result<(), Halt> {
    let container = source.meta.container;
    let mut cleared = stir.cleared;
    // GIF の塊は、名前を並べるだけでは読まない。
    let read = stir.reached.is_some_and(|reached| reached != 0) && !(container == Container::Gif && stir.listing);
    // 塊の読み手を作ると、次にゲームの流れから作るデコーダーの名乗りの大きさが変わる。
    if stir.named || read {
        let sniffing = ctx.dll().sniffing.read();
        ctx.dll_mut().sniffing = sniffing;
    }
    if (stir.named || read) && !ctx.dll().stirred {
        ctx.dll_mut().stirred = true;
        cleared = true;
    }
    if let Some(reached) = stir.reached {
        let asked = asked_in(frame::settle(ctx, api, source.owner)?, source.picture)?;
        let (before, sought) = (asked.reached, asked.sought);
        asked.sought = true;
        asked.reached = before.max(reached);
        if let (Some(end), false) = (source.meta.end, sought) {
            frame::again(ctx, api, source.owner, 0, end)?;
        }
        let fresh = source.meta.entries.get(before..reached).absent_default(Absent::PastEnd);
        cleared |= fresh.iter().any(|entry| matches!(entry, Entry::Block(block) if block.kind == Kind::Itxt));
        if container == Container::Jpeg {
            let decoding = frame::settle(ctx, api, source.owner)?;
            cleared |= !decoding.handled;
            decoding.handled = true;
        }
    }
    for place in stir.opened {
        let table = source.meta.block(place).is_some_and(|block| matches!(block.kind, Kind::Luminance | Kind::Chrominance));
        let first = asked_in(frame::settle(ctx, api, source.owner)?, source.picture)?.opened.insert(place);
        cleared |= first && table;
    }
    if cleared {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// `this` の読み手。
///
/// # 契約
/// - 拒む: 読み手のポインタでなければ `NotWicObject` で止まる
/// - 後: 読み手の写し @test(sake::guests wicmeta::the_default_host_matches_windows)
fn reader_at(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<MetaReader, End> {
    if let Object::Reader(reader) = object(ctx, api, this)? { Ok(reader.clone()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// IWICMetadataQueryReader::GetContainerFormat。
///
/// # 契約
/// - 拒む: 読み手でなければ `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。全体なら入れ物の、塊なら塊の種類の GUID を書いて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn get_metadata_format(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let source = reader_at(ctx, "IWICMetadataQueryReader::GetContainerFormat", this.0)?.source;
    let guid = match source.meta.block(source.place) {
        Some(block) => block.kind.guid(),
        None => container_guid(source.meta.container),
    };
    settled(given(out).and_then(|()| write(ctx, out, &guid)))
}

/// IWICMetadataQueryReader::GetLocation。
///
/// # 契約
/// - 拒む: 読み手でなければ `End`。書けなければ access violation
/// - 後: 数の出力先の NULL は E_INVALIDARG。書く所の NULL は、終わりの 0 を含む数だけを書いて S_OK。足りない所は何も書かずに INSUFFICIENTBUFFER。足りれば居場所と数を書いて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_location(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, text, count): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    let mut path = reader_at(ctx, "IWICMetadataQueryReader::GetLocation", this.0)?.path;
    if path.is_empty() {
        path.push(u16::from(b'/'));
    }
    path.push(0);
    let len = u32::try_from(path.len()).map_err(|_| state("居場所の長さ"))?;
    settled(given(count).and_then(|()| {
        if text.get() != 0 {
            if room.0 < len {
                return Err(Refusal::InsufficientBuffer.into());
            }
            let bytes: Vec<u8> = path.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            write(ctx, text, &bytes)?;
        }
        write(ctx, count, &len.to_le_bytes())
    }))
}

/// IWICMetadataQueryReader::GetMetadataByName。
///
/// # 契約
/// - 拒む: 読み手でない物と、答えを測っていない塊と名前なら `End`。読めないか書けなければ access violation
/// - 後: 名前の NULL は E_INVALIDARG。見つかれば値を書いて S_OK (書く所の NULL は書かないだけ)、無ければその訳の答え @test(sake::guests wicnames::the_default_host_matches_windows) @test(sake::guests wicnumbers::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 塊を探した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn get_metadata_by_name(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, name, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    settled(named(ctx, this.0, name, out))
}

#[cfg(kani)]
mod proofs;
