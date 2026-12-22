//! 絵のファイルのメタデータの読み手 (IWICMetadataQueryReader)。
//!
//! 全て Windows 実機 (guest/wicmeta.golden・guest/wicholds.golden・guest/wicmetaone.golden・guest/wicsteppng.golden・guest/wicstepjpeg.golden・
//! guest/wicstepgif.golden・guest/wicnames.golden・guest/wicnumbers.golden) で測った。
//! - 読み手は、デコーダーとその絵の参照を一つ持つ。塊の値は新しい読み手で、VARIANT には読み手の IUnknown を入れる。
//! - 居場所は、尋ねた名前をそのままつないだもの。
//! - 塊は初めて探したときに順に読み、最後のエラーと流れの位置に見える ([`stirred`])。

use std::collections::BTreeSet;
use std::rc::Rc;

use sake_image::{Container, Entry, Found, Kind, Meta, Miss, Place, Value};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::decoder::{Decoding, container_guid, faulted};
use super::frame;
use super::names::Listing;
use super::needs;
use super::objects::{Face, Halt, Object, add_ref, given, hand_out, made, object, query_interface, release, retain, settled, shown, write};
use super::rules::Refusal;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, Dll, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::{Interface, Slot, guid};
use crate::win::state;

/// IID_IWICMetadataQueryReader。
pub(super) const IID_READER: [u8; 16] = guid(0x3098_9668, 0xE1C9, 0x4597, [0xB3, 0x95, 0x45, 0x8E, 0xED, 0xB8, 0x08, 0xDF]);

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
#[derive(Clone, Debug)]
pub(super) struct Source {
    /// デコーダーか、その絵のポインタ。参照を一つ持つ。
    pub(super) owner: u32,
    /// 絵の番目。ファイルの全体なら `None`。
    pub(super) picture: Option<u32>,
    /// 塊の並び。
    pub(super) meta: Rc<Meta>,
    /// 並びの全体か、その中の塊。
    pub(super) place: Place,
}

/// メタデータの読み手。
#[derive(Clone, Debug)]
pub(in crate::win) struct MetaReader {
    /// 出どころ。
    pub(super) source: Source,
    /// 居場所。全体なら空。
    path: Vec<u16>,
}

/// 一つの塊の並びから、これまでに読んだところ。
#[derive(Clone, Debug)]
pub(super) struct Asked {
    /// 塊の並び。
    meta: Rc<Meta>,
    /// 中を開いた塊。
    pub(super) opened: BTreeSet<Place>,
    /// 初めから読んだ塊の数。
    pub(super) reached: usize,
    /// 塊を探して、流れを読み進めたか。
    sought: bool,
}

/// プロセスで、塊について初めてのことをしたか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Firsts {
    /// 塊を読んだ。
    block: bool,
    /// `/` で始まらない名前を尋ねた。
    slash: bool,
    /// iTXt の中の XMP の読み手を渡した。
    xmp: bool,
}

/// 一つの問い合わせの間にしたこと。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Stir {
    /// 数か ANSI の文字列を読み替えた。
    pub(super) cleared: bool,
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Option<u32>, Va) -> Result<(), Halt>)]
pub(super) fn from_picture(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, owner: u32, picture: Option<u32>, out: Va) -> Result<(), Halt> {
    let decoding = frame::settle(ctx, api, owner)?;
    let meta = if let Some(asked) = decoding.asked.get(&picture) {
        Rc::clone(&asked.meta)
    } else {
        let read = Meta::read(&decoding.data, decoding.file.container, picture).ok_or(Refusal::UnsupportedOperation)?;
        let meta = Rc::new(read);
        decoding.asked.insert(picture, Asked { meta: Rc::clone(&meta), opened: BTreeSet::new(), reached: 0, sought: false });
        meta
    };
    retain(ctx, api, owner)?;
    hand_out(ctx, Object::Reader(MetaReader { source: Source { owner, picture, meta, place: Place::Whole }, path: Vec::new() }), out)
}

/// `source` の並びから、これまでに読んだところ。
///
/// # 契約
/// - 拒む: デコーダーが覚えていなければ `End`
/// - 後: 読んだところ @test(sake::guests wicmeta::the_default_host_matches_windows)
///
/// 篩型で絞らない: 出どころはどれでも (拒む)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, &Source) -> Result<&Asked, End>)]
pub(super) fn asked<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, source: &Source) -> Result<&'c Asked, End> {
    frame::held(ctx, api, source.owner)?.asked.get(&source.picture).ok_or(state("メタデータの読み手のデコーダー"))
}

/// デコーダーの `picture` の並びから、これまでに読んだところを、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: デコーダーが覚えていなければ `End`
/// - 後: 読んだところを貸す @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: decoding
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 絵の番目はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Decoding, Option<u32>) -> Result<&mut Asked, End>)]
fn asked_in(decoding: &mut Decoding, picture: Option<u32>) -> Result<&mut Asked, End> {
    decoding.asked.get_mut(&picture).ok_or(state("メタデータの読み手のデコーダー"))
}

/// 塊を探したり開いたりしたことを、最後のエラーと流れの位置に見せる。
///
/// # 契約
/// - 拒む: PNG の流れの中身が、作ったときと違えば `ChangedFile` で止まる
/// - 後: 最後のエラーが 0 になるのは、読み替えたとき・プロセスで初めて塊を読んだとき・iTXt を初めて読んだとき・JPEG の塊を初めて探したとき・量子化の表を初めて開いたとき。PNG の塊を初めて探すと、流れは最後に読んだ塊の頭の後へ動く @test(sake::guests wicsteppng::the_default_host_matches_windows) @test(sake::guests wicstepjpeg::the_default_host_matches_windows) @test(sake::guests wicstepgif::the_default_host_matches_windows) @test(sake::guests wicmetaone::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読む途中で止まる
///
/// 篩型で絞らない: したことはどれでも
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, &Source, Stir) -> Result<(), Halt>)]
pub(super) fn stirred(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, source: &Source, stir: Stir) -> Result<(), Halt> {
    let container = source.meta.container;
    let mut cleared = stir.cleared;
    if let Some(reached) = stir.reached {
        let asked = asked_in(frame::settle(ctx, api, source.owner)?, source.picture)?;
        let (before, sought) = (asked.reached, asked.sought);
        asked.sought = true;
        asked.reached = before.max(reached);
        if let (Some(end), false) = (source.meta.end, sought) {
            frame::again(ctx, api, source.owner, 0, end)?;
        }
        let fresh = source.meta.entries.get(before..reached).unwrap_or(&[]);
        cleared |= fresh.iter().any(|entry| matches!(entry, Entry::Block(block) if block.kind == Kind::Itxt));
        // GIF の塊は、名前を並べるだけでは読まない。
        if reached != 0 && !(container == Container::Gif && stir.listing) && !ctx.dll().firsts.block {
            ctx.dll_mut().firsts.block = true;
            cleared = true;
        }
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
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, u32) -> Result<MetaReader, End>)]
fn reader_at(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<MetaReader, End> {
    if let Object::Reader(reader) = object(ctx, api, this)? { Ok(reader.clone()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// IWICMetadataQueryReader::GetContainerFormat。
///
/// # 契約
/// - 拒む: 読み手でなければ `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。全体なら入れ物の、塊なら塊の種類の GUID を書いて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, Va)) -> Result<Reply, End>)]
fn get_metadata_format(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (u32, Va)) -> Result<Reply, End> {
    let source = reader_at(ctx, "IWICMetadataQueryReader::GetContainerFormat", this)?.source;
    let guid = source.meta.block(source.place).map_or_else(|| container_guid(source.meta.container), |block| block.kind.guid());
    settled(given(out).and_then(|()| write(ctx, out, &guid)))
}

/// IWICMetadataQueryReader::GetLocation。
///
/// # 契約
/// - 拒む: 読み手でなければ `End`。書けなければ access violation
/// - 後: 数の出力先の NULL は E_INVALIDARG。書く所の NULL は、終わりの 0 を含む数だけを書いて S_OK。足りない所は何も書かずに INSUFFICIENTBUFFER。足りれば居場所と数を書いて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, u32, Va, Va)) -> Result<Reply, End>)]
fn get_location(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, room, text, count): (u32, u32, Va, Va)) -> Result<Reply, End> {
    let mut path = reader_at(ctx, "IWICMetadataQueryReader::GetLocation", this)?.path;
    if path.is_empty() {
        path.push(u16::from(b'/'));
    }
    path.push(0);
    let len = u32::try_from(path.len()).map_err(|_| state("居場所の長さ"))?;
    settled(given(count).and_then(|()| {
        if text.get() != 0 {
            if room < len {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塊を探した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, Va, Va)) -> Result<Reply, End>)]
fn get_metadata_by_name(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, name, out): (u32, Va, Va)) -> Result<Reply, End> {
    settled(named(ctx, this, name, out))
}

/// [`get_metadata_by_name`] の中身。
///
/// # 契約
/// - 拒む: [`get_metadata_by_name`] の拒むもの
/// - 後: 値を書いた @test(sake::guests wicnames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塊を探した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32, Va, Va) -> Result<(), Halt>)]
fn named(ctx: &mut Ctx<'_, '_, Windowscodecs>, this: u32, name: Va, out: Va) -> Result<(), Halt> {
    const API: &str = "IWICMetadataQueryReader::GetMetadataByName";
    let reader = reader_at(ctx, API, this)?;
    given(name)?;
    let text = needs::units(ctx, name)?;
    let source = &reader.source;
    let ansi = needs::narrowing(ctx);
    let answer = source.meta.find(source.place, &text, &asked(ctx, API, source)?.opened, ansi);
    stirred(ctx, API, source, Stir { cleared: answer.cleared, reached: answer.reached, opened: answer.opened, listing: false })?;
    match answer.result {
        Ok(Found::Value(value)) => {
            if out.get() != 0 {
                variant(ctx, out, &value)?;
            }
            Ok(())
        }
        Ok(Found::Block(place)) => {
            if out.get() != 0 {
                if matches!(place, Place::Xmp(_)) && !ctx.dll().firsts.xmp {
                    ctx.dll_mut().firsts.xmp = true;
                    ctx.set_last_error(WinError::SUCCESS)?;
                }
                inner(ctx, API, &reader, place, &text, out)?;
            }
            if !ctx.dll().sought.gif {
                ctx.dll_mut().sought.gif = true;
                ctx.set_last_error(WinError::ENVVAR_NOT_FOUND)?;
            }
            Ok(())
        }
        Err(miss) => {
            let whole = source.place == Place::Whole;
            if miss == Miss::Slash && whole && !ctx.dll().firsts.slash {
                ctx.dll_mut().firsts.slash = true;
                ctx.set_last_error(WinError::ACCESS_DENIED)?;
            }
            Err(missed(miss, whole).map_or_else(|| unsupported(API, WindowscodecsCase::Metadata).into(), Halt::from))
        }
    }
}

/// 見つからない訳の答え。`whole` は全体の読み手に尋ねたか。
///
/// # 契約
/// - 拒む: 測っていない塊と名前は `None`
/// - 後: 訳ごとの答え @test(sake::guests wicnames::the_default_host_matches_windows) @kani(wic_misses_are_failures)
///
/// 篩型で絞らない: 列挙の値だけ
#[flux_rs::spec(fn(Miss, bool) -> Option<Refusal>)]
const fn missed(miss: Miss, whole: bool) -> Option<Refusal> {
    Some(match miss {
        Miss::Slash if whole => Refusal::PropertyNotSupported,
        Miss::Slash | Miss::Star => Refusal::RootOnly,
        Miss::Kind => Refusal::WrongState,
        Miss::Word => Refusal::InvalidQuery,
        Miss::Index => Refusal::InvalidQueryCharacter,
        Miss::Far => Refusal::ValueOverflow,
        Miss::Absent => Refusal::PropertyNotFound,
        Miss::Argument => Refusal::InvalidArgument,
        Miss::Within => Refusal::UnexpectedMetadata,
        Miss::Mismatch => Refusal::TypeMismatch,
        Miss::Range => Refusal::TypeOverflow,
        Miss::Broken(fault) => faulted(fault),
        Miss::Unmeasured => return None,
    })
}

/// 塊 `place` の新しい読み手を VARIANT に書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: 読み手の参照は 1 で、`parent` と同じデコーダーの参照を一つ持つ。居場所は `parent` の居場所に `text` をつないだもの @test(sake::guests wicholds::the_default_host_matches_windows) @test(sake::guests wicnames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: 塊はどれでも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, &MetaReader, Place, &[u16], Va) -> Result<(), Halt>)]
fn inner(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, parent: &MetaReader, place: Place, text: &[u16], out: Va) -> Result<(), Halt> {
    let source = Source { place, ..parent.source.clone() };
    retain(ctx, api, source.owner)?;
    let addr = made(ctx, Object::Reader(MetaReader { source, path: [parent.path.as_slice(), text].concat() }))?;
    let unknown = shown(ctx, addr, Face::Unknown)?;
    write(ctx, out, &laid(VT_UNKNOWN, unknown, 0))
}

/// VT_UNKNOWN。
const VT_UNKNOWN: u8 = 13;

/// 種類 `kind` と二つの語の PROPVARIANT。
///
/// # 契約
/// - 後: 種類・0 の予約・値の 16 バイト @test(sake::guests wicmeta::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (並べるだけ)
#[flux_rs::spec(fn(u8, u32, u32) -> [u8; 16])]
const fn laid(kind: u8, first: u32, second: u32) -> [u8; 16] {
    let ([a, b, c, d], [e, f, g, h]) = (first.to_le_bytes(), second.to_le_bytes());
    [kind, 0, 0, 0, 0, 0, 0, 0, a, b, c, d, e, f, g, h]
}

/// VT_VECTOR の、PROPVARIANT の二つ目のバイト。
const VECTOR: u8 = 0x10;

/// 値を PROPVARIANT に書く。文字列と並びは新しいブロックに置く。
///
/// # 契約
/// - 拒む: ブロックを取れなければ E_OUTOFMEMORY。書けなければ access violation
/// - 後: 値の種類ごとの PROPVARIANT @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake::guests wickinds::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &Value) -> Result<(), Halt>)]
fn variant(ctx: &mut Ctx<'_, '_, Windowscodecs>, out: Va, value: &Value) -> Result<(), Halt> {
    let count = |len: usize| u32::try_from(len).map_err(|_| Halt::from(Refusal::OutOfMemory));
    let laid = match value {
        Value::Empty => laid(0, 0, 0),
        Value::Flag(flag) => laid(11, u32::from(*flag), 0),
        Value::Byte(byte) => laid(17, u32::from(*byte), 0),
        Value::Short(word) => laid(18, u32::from(*word), 0),
        Value::Long(long) => laid(19, *long, 0),
        Value::Text(text) => laid(30, placed(ctx, &[text.as_slice(), &[0]].concat())?, 0),
        Value::Wide(units) => {
            let bytes: Vec<u8> = units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
            laid(31, placed(ctx, &bytes)?, 0)
        }
        Value::Blob(bytes) => laid(65, count(bytes.len())?, placed(ctx, bytes)?),
        Value::Bytes(bytes) => vector(laid(17, count(bytes.len())?, placed(ctx, bytes)?)),
        Value::Shorts(words) => {
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            vector(laid(18, count(words.len())?, placed(ctx, &bytes)?))
        }
        Value::Block(_) => return Err(state("塊の値").into()),
    };
    write(ctx, out, &laid)
}

/// 並びの種類にする。
///
/// # 契約
/// - 後: 種類に VT_VECTOR を足した PROPVARIANT @test(sake::guests wicmeta::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
#[flux_rs::spec(fn([u8; 16]) -> [u8; 16])]
const fn vector(laid: [u8; 16]) -> [u8; 16] {
    let [kind, _, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = laid;
    [kind, VECTOR, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// `bytes` を新しいブロックに置く。
///
/// # 契約
/// - 拒む: ブロックを取れなければ E_OUTOFMEMORY
/// - 後: CoTaskMemFree で返せるブロックの番地 @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
///
/// 篩型で絞らない: 中身はどのバイト列でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &[u8]) -> Result<u32, Halt>)]
pub(super) fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, bytes: &[u8]) -> Result<u32, Halt> {
    let size = u32::try_from(bytes.len()).map_err(|_| Refusal::OutOfMemory)?;
    let addr = needs::block(ctx, size)?.ok_or(Refusal::OutOfMemory)?;
    if !bytes.is_empty() {
        write(ctx, Va::new(addr), bytes)?;
    }
    Ok(addr)
}

/// IWICMetadataQueryReader::GetEnumerator。
///
/// # 契約
/// - 拒む: 読み手でなければ `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。名前を初めから並べる、参照 1 の IEnumString を書いて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, Va)) -> Result<Reply, End>)]
fn get_enumerator(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "IWICMetadataQueryReader::GetEnumerator";
    let source = reader_at(ctx, API, this)?.source;
    settled(given(out).and_then(|()| {
        retain(ctx, API, source.owner)?;
        hand_out(ctx, Object::Names(Listing { source, at: 0, copied: false }), out)
    }))
}

#[cfg(kani)]
mod proofs;
