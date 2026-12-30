//! 絵のファイルのメタデータの読み手 (IWICMetadataQueryReader)。
//!
//! 全て Windows 実機 (guest/wicmeta.golden・guest/wicholds.golden・guest/wicmetaone.golden・guest/wicsteppng.golden・guest/wicstepjpeg.golden・
//! guest/wicstepgif.golden・guest/wicnames.golden・guest/wicnumbers.golden) で測った。
//! - 読み手は、デコーダーとその絵の参照を一つ持つ。塊の値は新しい読み手で、VARIANT には読み手の IUnknown を入れる。
//! - 居場所は、尋ねた名前をそのままつないだもの。
//! - 塊は初めて探したときに順に読み、最後のエラーと流れの位置に見える ([`stirred`])。

use super::objects::creating;
use sake_windowscodecs_core::metadata::creating as creations;
use sake_num::{Absent, OrAbsent};

use sake_image::{Container, Entry, Found, Kind, Miss, Place, Value};

use super::Windowscodecs;
pub(super) use sake_windowscodecs_core::metadata::state::{Asked, MetaReader, Source};
use sake::win::step::Guest;
use sake_windowscodecs_core::metadata::calls;
use super::cases::WindowscodecsCase;
use super::decoder::{Decoding, container_guid, faulted};
use super::frame;
use super::loads;
use super::needs;
use super::objects::{Face, Halt, Object, given, made, object, release, retain, settled, shown, write, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::companions::Deed;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;

#[cfg(kani)]
use naming::missed;
#[cfg(kani)]
use values::vector;

mod values;
mod naming;

pub(super) use values::{placed};
use values::{VT_UNKNOWN, laid, variant};
use naming::named;


/// IWICMetadataQueryReader。並びは wincodec.h の宣言の順。
pub static IWICMETADATAQUERYREADER: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICMetadataQueryReader",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICMetadataQueryReader::GetContainerFormat", pure(listings) calls::get_container_format)),
        Slot::Api(api!(Windowscodecs, "IWICMetadataQueryReader::GetLocation", pure(listings) calls::get_location)),
        Slot::Api(api!(Windowscodecs, "IWICMetadataQueryReader::GetMetadataByName", get_metadata_by_name)),
        Slot::Api(api!(Windowscodecs, "IWICMetadataQueryReader::GetEnumerator", step(creating) creations::GetEnumerator)),
    ],
};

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

/// 表の行が借りる状態。
pub(crate) fn listings<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>) -> calls::State<'a> {
    let process = ctx.process();
    let (windowscodecs, _, _, env) = ctx.layers();
    calls::State { listings: windowscodecs, guest: Guest::new(env, process) }
}

impl calls::Listings for Windowscodecs {
    fn located(&self, at: u32) -> Option<calls::Located> {
        let Some(Object::Reader(reader)) = self.objects.kind_ref(at) else { return None };
        let source = &reader.source;
        let format = match source.meta.block(source.place) {
            Some(block) => block.kind.guid(),
            None => container_guid(source.meta.container),
        };
        Some(calls::Located { format, path: reader.path.clone() })
    }

    fn rewind(&mut self, at: u32) -> bool {
        let Some(Object::Names(listing)) = self.objects.kind_mut(at) else { return false };
        listing.at = 0;
        true
    }

    fn position(&self, at: u32) -> Option<calls::Position> {
        let Some(Object::Names(listing)) = self.objects.kind_ref(at) else { return None };
        let source = &listing.source;
        let len = match source.meta.block(source.place) {
            Some(block) => block.items.len(),
            None => source.meta.entries.len(),
        };
        let Some(Object::Decoder(decoding)) = self.objects.kind_ref(source.owner) else { return None };
        let asked = decoding.asked.get(&source.picture)?;
        let read = if source.place == Place::Whole { calls::Read::Reached(asked.reached) } else { calls::Read::Opened(asked.opened.contains(&source.place)) };
        Some(calls::Position { at: listing.at, len, read })
    }

    fn advance(&mut self, at: u32, to: usize) {
        if let Some(Object::Names(listing)) = self.objects.kind_mut(at) {
            listing.at = to;
        }
    }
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
