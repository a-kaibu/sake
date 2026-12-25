//! メモリの上の流れ (shlwapi の `SHCreateMemStream` と、その IStream)。
//!
//! Windows 実機 (808) で測った決まり (guest/memstream.golden):
//! - 位置と長さは 32 ビットで、Seek・SetSize の上の 32 ビットは見ない (CopyTo の数だけは 64 ビット)。Seek の移動は符号付きで、0 から 0x7FFFFFFF の外へは
//!   STG_E_INVALIDFUNCTION、知らない起点は STG_E_INVALIDPARAMETER で、どちらも動かさず何も書かない。長さを越えてもよい。
//! - Read は、読む数が 0 でなく中身の残りが無いときだけ S_FALSE。Write は長さとの間を 0 で埋めて伸ばす (数が 0 なら伸ばさない)。
//! - SetSize は位置を変えず、伸ばした所は 0。Commit は S_OK、Revert・LockRegion・UnlockRegion は E_NOTIMPL。
//! - Clone は中身を分け合い、位置だけを写す。
//! - 最後のエラーは、combase がまだ読み込まれていないときの SHCreateMemStream だけが、combase を読み込んで 2 にし、他は変えない。
//!
//! 中身はプロセスのヒープのブロックに置く。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, DataLength, Flags, Offset, SeekOrigin};
use crate::cases::ShlwapiCase;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::{Length, read_bytes};
use sake::win::ole32::com::{Counted, IID_IUNKNOWN, Interface, Released, S_OK, Slot, added, guid, released};
use sake::win::state;
use super::{Shlwapi, needs};

/// メモリの上の流れを作る関数。
pub static APIS: [Api; 1] = [
    api!(Shlwapi, "SHCreateMemStream", sh_create_mem_stream),
];

/// SHCreateMemStream の流れの IStream (objidl.h の宣言の順)。
pub static MEMORY_STREAM: Interface = Interface {
    module: sake::win::api::Dll::Shlwapi,
    name: "IStream",
    slots: &[
        Slot::Api(api!(Shlwapi, "IStream::QueryInterface", query_interface)),
        Slot::Api(api!(Shlwapi, "IStream::AddRef", add_ref)),
        Slot::Api(api!(Shlwapi, "IStream::Release", release)),
        Slot::Api(api!(Shlwapi, "IStream::Read", read)),
        Slot::Api(api!(Shlwapi, "IStream::Write", write)),
        Slot::Api(api!(Shlwapi, "IStream::Seek", seek)),
        Slot::Api(api!(Shlwapi, "IStream::SetSize", set_size)),
        Slot::Api(api!(Shlwapi, "IStream::CopyTo", copy_to)),
        Slot::Api(api!(Shlwapi, "IStream::Commit", commit)),
        Slot::Api(api!(Shlwapi, "IStream::Revert", revert)),
        Slot::Api(api!(Shlwapi, "IStream::LockRegion", lock_region)),
        Slot::Api(api!(Shlwapi, "IStream::UnlockRegion", unlock_region)),
        Slot::Api(api!(Shlwapi, "IStream::Stat", stat)),
        Slot::Api(api!(Shlwapi, "IStream::Clone", twin)),
    ],
};

/// S_FALSE・E_NOTIMPL・E_NOINTERFACE・STG_E_INVALIDFUNCTION・STG_E_INVALIDPARAMETER。
const S_FALSE: u32 = 1;
const E_NOTIMPL: u32 = 0x8000_4001;
const E_NOINTERFACE: u32 = 0x8000_4002;
const STG_E_INVALIDFUNCTION: u32 = 0x8003_0001;
const STG_E_INVALIDPARAMETER: u32 = 0x8003_0057;
/// STREAM_SEEK_SET・STREAM_SEEK_CUR・STREAM_SEEK_END。
const SEEK_SET: u32 = 0;
const SEEK_CUR: u32 = 1;
const SEEK_END: u32 = 2;
/// STGTY_STREAM と STGM_READWRITE。
const STGTY_STREAM: u32 = 2;
const STGM_READWRITE: u32 = 2;
/// 流れが答える他の IID と、別のオブジェクトを返す IID (IMarshal・IAgileObject)。
const IID_ISEQUENTIALSTREAM: [u8; 16] = guid(0x0C73_3A30, 0x2A1C, 0x11CE, [0xAD, 0xE5, 0x00, 0xAA, 0x00, 0x44, 0x77, 0x3D]);
const IID_ISTREAM: [u8; 16] = guid(0x0000_000C, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
const IID_IMARSHAL: [u8; 16] = guid(0x0000_0003, 0x0000, 0x0000, [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46]);
const IID_IAGILEOBJECT: [u8; 16] = guid(0x94EA_2B94, 0xE9CC, 0x49E0, [0xC0, 0xFF, 0xEE, 0x64, 0xCA, 0x8F, 0x5B, 0x90]);
/// 初めに取る容量。
const FIRST_CAPACITY: u32 = 64;

/// 流れの中身 (Clone と分け合う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Data {
    /// ヒープのブロック。
    #[save(1)]
    block: u32,
    /// ブロックの大きさ。
    #[save(2)]
    capacity: u32,
    /// 中身の長さ。
    #[save(3)]
    length: u32,
    /// 分け合う流れの数。
    #[save(4)]
    sharers: u32,
}

/// 作った流れの全て。
#[derive(Debug, Default, Save)]
pub(super) struct MemStreams {
    /// 流れの番地から、中身の番号へ。
    #[save(1)]
    streams: Counted<u32>,
    /// 流れの番地から、位置へ。
    #[save(2)]
    positions: std::collections::BTreeMap<u32, u32>,
    /// 中身の番号から、中身へ。
    #[save(3)]
    data: std::collections::BTreeMap<u32, Data>,
    /// 次の中身の番号。
    #[save(4)]
    next: u32,
}

/// 流れ一つの今。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stream {
    /// 中身の番号。
    id: u32,
    /// 位置。
    position: u32,
    /// 中身。
    data: Data,
}

/// QueryInterface の IID への答え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// 同じポインタ。
    Same,
    /// 別のオブジェクト。
    Marshaled,
    /// 知らない。
    Unknown,
}

/// `iid` への答え方。
///
/// # 契約
/// - 後: IUnknown・ISequentialStream・IStream は `Same`、IMarshal・IAgileObject は `Marshaled`、他は `Unknown` @kani(mem_stream_faces) @test(sake::guests memstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの IID はどれでも
const fn face(iid: &[u8; 16]) -> Face {
    match *iid {
        IID_IUNKNOWN | IID_ISEQUENTIALSTREAM | IID_ISTREAM => Face::Same,
        IID_IMARSHAL | IID_IAGILEOBJECT => Face::Marshaled,
        _ => Face::Unknown,
    }
}

/// 引数を見ずに決まった答えを返す関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plain {
    /// 溜めた書き込みは無いので、いつも済んでいる。
    Commit,
    /// 取り消しは無い。
    Revert,
    /// 範囲の鍵は無い。
    LockRegion,
    /// 範囲の鍵は無い。
    UnlockRegion,
}

impl Plain {
    /// 流れの関数の答え。
    ///
    /// # 契約
    /// - 後: Commit だけが S_OK、他は E_NOTIMPL @kani(mem_stream_plain) @test(sake::guests memstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 関数の種類は型で決まる
    const fn answer(self) -> u32 {
        match self {
            Plain::Commit => S_OK,
            Plain::Revert | Plain::LockRegion | Plain::UnlockRegion => E_NOTIMPL,
        }
    }
}

/// 位置 `position`・長さ `length` の流れの、起点 `origin` から `by` 動いた先。
///
/// # 契約
/// - 拒む: 知らない起点は STG_E_INVALIDPARAMETER、0 から 0x7FFFFFFF の外は STG_E_INVALIDFUNCTION
/// - 後: 起点に符号付きの `by` を足した位置 @kani(mem_stream_seek) @test(sake::guests memstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの値はどれでも (外れれば拒む)
const fn sought(position: u32, length: u32, by: u32, origin: u32) -> Result<u32, u32> {
    let start = match origin {
        SEEK_SET => 0,
        SEEK_CUR => position,
        SEEK_END => length,
        _ => return Err(STG_E_INVALIDPARAMETER),
    };
    match start.checked_add_signed(by.cast_signed()) {
        Some(to) if to <= i32::MAX.cast_unsigned() => Ok(to),
        Some(_) | None => Err(STG_E_INVALIDFUNCTION),
    }
}

/// 位置 `position`・長さ `length` の流れから `count` バイトを頼んで読める数。
///
/// # 契約
/// - 後: 頼んだ数と残りの小さい方 (位置が長さを越えていれば 0) @kani(mem_stream_spans) @test(sake::guests memstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの値はどれでも
const fn readable(position: u32, length: u32, count: u32) -> u32 {
    let left = length.saturating_sub(position);
    if count < left { count } else { left }
}

/// 位置 `position`・長さ `length` の流れから、64 ビットの数 (`count` と上の `above`) を頼んで写せる数。
///
/// # 契約
/// - 拒む: 位置が長さを越えていて頼んだ数が 0 でなければ `None` (実機は中身の後ろの、別のデータを写す)
/// - 後: 頼んだ数と残りの小さい方 @kani(mem_stream_copies) @test(sake::guests memstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの値はどれでも (外れれば拒む)
const fn copyable(position: u32, length: u32, count: u32, above: u32) -> Option<u32> {
    let asked = if above == 0 { count } else { u32::MAX };
    if asked != 0 && position > length { None } else { Some(readable(position, length, asked)) }
}

/// 位置 `position` に `count` バイトを書いた後の、位置と長さ (元の長さは `length`)。
///
/// # 契約
/// - 拒む: 書いた終わりが 0x7FFFFFFF を越えれば `None`
/// - 後: 位置は書いた終わり。長さは、数が 0 ならそのまま、他は元の長さと終わりの大きい方 @kani(mem_stream_spans) @test(sake::guests memstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの値はどれでも (外れれば拒む)
const fn written(position: u32, length: u32, count: u32) -> Option<(u32, u32)> {
    match position.checked_add(count) {
        Some(end) if end <= i32::MAX.cast_unsigned() => Some((end, if count == 0 || end < length { length } else { end })),
        Some(_) | None => None,
    }
}

/// `this` の流れの今。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 中身の番号・位置・中身 @test(sake::guests memstream::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn stream(ctx: &Ctx<'_, '_, Shlwapi>, api: &'static str, this: u32) -> Result<Stream, End> {
    let known = &ctx.dll().memory;
    let id = known.streams.counted_value(this).ok_or(unsupported(api, ShlwapiCase::NotMemoryStream))?;
    let position = *known.positions.get(&this).ok_or(state("メモリの流れの位置"))?;
    let data = *known.data.get(&id).ok_or(state("メモリの流れの中身"))?;
    Ok(Stream { id, position, data })
}

/// 中身 `id` の新しい流れ。
///
/// # 契約
/// - 拒む: 区画が尽きれば `Limit`、kome の失敗は `End`
/// - 後: 中身 `id` を持つ、位置 `position`・参照 1 の流れの番地 @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番号は [`sh_create_mem_stream`] と [`stream`] の答え
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, u32) -> Result<u32, End>)]
fn open(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, id: u32, position: u32) -> Result<u32, End> {
    if let Some(data) = ctx.dll_mut().memory.data.get_mut(&id) {
        data.sharers = added(data.sharers).ok_or(unsupported(api, ShlwapiCase::OutOfHeap))?;
    }
    let addr = ctx.com_object(&MEMORY_STREAM)?;
    let memory = &mut ctx.dll_mut().memory;
    memory.streams.counted_insert(addr, id);
    memory.positions.insert(addr, position);
    Ok(addr)
}

/// 中身 `id` の長さを `length` にする。
///
/// # 契約
/// - 拒む: 取れないヒープは `Unsupported`、kome の失敗は `End`
/// - 後: 長さが `length` になり、伸びた所は 0 @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
///
/// 篩型で絞らない: 長さは [`written`] か SetSize の数 (大きければヒープが拒む)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, u32) -> Result<(), End>)]
fn resize(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, id: u32, length: u32) -> Result<(), End> {
    let mut data = *ctx.dll().memory.data.get(&id).ok_or(state("メモリの流れの中身"))?;
    if length > data.capacity {
        let wished = data.capacity.saturating_mul(2).max(length);
        let (block, capacity) = match needs::heap_alloc(ctx, wished, false)? {
            Some(block) => (block, wished),
            None => (needs::heap_alloc(ctx, length, false)?.ok_or(unsupported(api, ShlwapiCase::OutOfHeap))?, length),
        };
        let bytes = contents(ctx, api, data.block, data.length)?;
        store(ctx, api, block, &bytes)?;
        needs::heap_free(ctx, data.block);
        (data.block, data.capacity) = (block, capacity);
    }
    if let Some(gap) = length.checked_sub(data.length) {
        store(ctx, api, data.block.wrapping_add(data.length), &vec![0; sake::guest::host_len(gap)])?;
    }
    data.length = length;
    ctx.dll_mut().memory.data.insert(id, data);
    Ok(())
}

/// ゲストのメモリの `from` から `count` バイト。
///
/// # 契約
/// - 拒む: 読めない番地は `Unsupported`、kome の失敗は `End`
/// - 後: `from` からの `count` バイト @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, u32) -> Result<Vec<u8>, End>)]
fn contents(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, from: u32, count: u32) -> Result<Vec<u8>, End> {
    if count == 0 {
        return Ok(Vec::new());
    }
    read_bytes(ctx.process(), ctx.env(), from, Length::Counted(count))?.ok_or(unsupported(api, ShlwapiCase::UnreadableStreamData))
}

/// 中身のブロックの `to` に `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けないブロックは `Unsupported`、kome の失敗は `End`
/// - 後: `to` から `bytes` がある @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, &[u8]) -> Result<(), End>)]
fn store(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, to: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(to), bytes).or_unsupported(api, ShlwapiCase::OutOfHeap)
}

/// 流れ `this` の今の位置に `bytes` を書く。
///
/// # 契約
/// - 拒む: この流れでないポインタ、取れないヒープ、0x7FFFFFFF を越える位置は `End`
/// - 後: 今の位置に `bytes` があり、位置はその終わり @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長さを変えた後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, &[u8]) -> Result<(), End>)]
fn append(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, this: u32, bytes: &[u8]) -> Result<(), End> {
    let now = stream(ctx, api, this)?;
    let count = u32::try_from(bytes.len()).map_err(|_| unsupported(api, ShlwapiCase::OutOfHeap))?;
    let (position, length) = written(now.position, now.data.length, count).ok_or(unsupported(api, ShlwapiCase::OutOfHeap))?;
    if length != now.data.length {
        resize(ctx, api, now.id, length)?;
    }
    if count != 0 {
        let block = stream(ctx, api, this)?.data.block;
        store(ctx, api, block.wrapping_add(now.position), bytes)?;
    }
    ctx.dll_mut().memory.positions.insert(this, position);
    Ok(())
}

/// 流れ `this` の今の位置から `count` バイトまで読む。
///
/// # 契約
/// - 拒む: この流れでないポインタは `End`
/// - 後: 今の位置から [`readable`] のバイト。位置はその後ろ @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, u32) -> Result<Vec<u8>, End>)]
fn take_bytes(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, this: u32, count: u32) -> Result<Vec<u8>, End> {
    let now = stream(ctx, api, this)?;
    let got = readable(now.position, now.data.length, count);
    let bytes = contents(ctx, api, now.data.block.wrapping_add(now.position), got)?;
    ctx.dll_mut().memory.positions.insert(this, now.position.saturating_add(got));
    Ok(bytes)
}

/// NULL でない出力先 `out` に語を書く。
///
/// # 契約
/// - 拒む: kome の失敗は `End`。書けない出力先はアクセス違反の答え
/// - 後: NULL なら何もせず、他は語を並べて書く @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, u32, &[u32]) -> Result<Result<(), Reply>, End>)]
fn put_optional(ctx: &mut Ctx<'_, '_, Shlwapi>, out: u32, words: &[u32]) -> Result<Result<(), Reply>, End> {
    if out == 0 {
        return Ok(Ok(()));
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    ctx.write_or_raise(Va::new(out), &bytes)
}

/// SHCreateMemStream。
///
/// # 契約
/// - 拒む: 読めない元と取れないヒープは `Unsupported`、kome の失敗は `End`
/// - 後: 元の写し (元が NULL なら空) を持つ、位置 0・参照 1 の流れ。最後のエラーは、combase がまだ読み込まれていなければ ERROR_FILE_NOT_FOUND、他は変えない @test(sake::guests memstream::the_default_host_matches_windows) @test(sake::guests delaymods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを作った後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, DataLength)) -> Result<Reply, End>)]
fn sh_create_mem_stream(ctx: &mut Ctx<'_, '_, Shlwapi>, (from, size): (Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "SHCreateMemStream";
    let bytes = contents(ctx, API, from.get(), if from.get() == 0 { 0 } else { size.0 })?;
    let length = u32::try_from(bytes.len()).map_err(|_| unsupported(API, ShlwapiCase::OutOfHeap))?;
    let capacity = length.max(FIRST_CAPACITY);
    let block = needs::heap_alloc(ctx, capacity, false)?.ok_or(unsupported(API, ShlwapiCase::OutOfHeap))?;
    store(ctx, API, block, &bytes)?;
    let memory = &mut ctx.dll_mut().memory;
    let id = memory.next;
    memory.next = id.wrapping_add(1);
    memory.data.insert(id, Data { block, capacity, length, sharers: 0 });
    let addr = open(ctx, API, id, 0)?;
    if let Some(error) = needs::load_streams(ctx, API)? {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(addr))
}

/// IStream::QueryInterface。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`、IMarshal と IAgileObject (別のオブジェクトを返す) と NULL の出力先は `Unsupported`。読めない IID と書けない出力先はアクセス違反の答え
/// - 後: IUnknown・ISequentialStream・IStream は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL を書いて E_NOINTERFACE @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::QueryInterface";
    stream(ctx, API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, ShlwapiCase::NullStreamOut));
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(raise) => return Ok(raise),
    };
    let (found, answer) = match face(&wanted) {
        Face::Same => {
            ctx.dll_mut().memory.streams.counted_add(this.0)?;
            (this.0, S_OK)
        }
        Face::Marshaled => return Err(unsupported(API, ShlwapiCase::MarshaledStream)),
        Face::Unknown => (0, E_NOINTERFACE),
    };
    Ok(put_optional(ctx, out.get(), &[found])?.err().unwrap_or(Reply::Return(answer)))
}

/// IStream::AddRef。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やせずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Shlwapi>, (this,): (ComObject,)) -> Result<Reply, End> {
    stream(ctx, "IStream::AddRef", this.0)?;
    Ok(Reply::Return(ctx.dll_mut().memory.streams.counted_add(this.0)?))
}

/// IStream::Release。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 参照を一つ減らした残り。0 なら流れを消し、中身を分け合う最後の流れなら中身のブロックも返す @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から外した後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, Shlwapi>, (this,): (ComObject,)) -> Result<Reply, End> {
    stream(ctx, "IStream::Release", this.0)?;
    let (left, last) = ctx.dll_mut().memory.streams.counted_release(this.0)?;
    if let Some(id) = last {
        let memory = &mut ctx.dll_mut().memory;
        memory.positions.remove(&this.0);
        let shared = memory.data.get_mut(&id).ok_or(state("メモリの流れの中身"))?;
        match released(shared.sharers).ok_or(state("分け合う流れの無い中身"))? {
            Released::Left(left) => shared.sharers = left.get(),
            Released::Last => {
                let block = shared.block;
                memory.data.remove(&id);
                needs::heap_free(ctx, block);
            }
        }
        ctx.free_com_object(this.0)?;
    }
    Ok(Reply::Return(left))
}

/// IStream::Read。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。書けない出力先はアクセス違反の答え
/// - 後: 今の位置から [`readable`] のバイトを写して位置を進め、数を NULL でない出力先に書く。頼んだ数が 0 でなく何も読めなければ S_FALSE、他は S_OK @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を進めた後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
fn read(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    let bytes = take_bytes(ctx, "IStream::Read", this.0, count.0)?;
    if !bytes.is_empty()
        && let Err(raise) = ctx.write_or_raise(buffer, &bytes)?
    {
        return Ok(raise);
    }
    let got = u32::try_from(bytes.len()).map_err(|_| state("読んだ数"))?;
    let answer = if count.0 != 0 && got == 0 { S_FALSE } else { S_OK };
    Ok(put_optional(ctx, done.get(), &[got])?.err().unwrap_or(Reply::Return(answer)))
}

/// IStream::Write。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。読めない元と取れないヒープは `Unsupported`。書けない出力先はアクセス違反の答え
/// - 後: [`append`] で書き、書いた数を NULL でない出力先に書いて S_OK @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 中身を書いた後で数を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Write";
    let bytes = contents(ctx, API, buffer.get(), count.0)?;
    append(ctx, API, this.0, &bytes)?;
    Ok(put_optional(ctx, done.get(), &[count.0])?.err().unwrap_or(Reply::Return(S_OK)))
}

/// IStream::Seek。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。書けない出力先はアクセス違反の答え
/// - 後: [`sought`] の位置へ動かし、NULL でない出力先に 64 ビットで書いて S_OK。失敗は動かさず何も書かない @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 動かした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End>)]
fn seek(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, by, _above, origin, out): (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End> {
    let now = stream(ctx, "IStream::Seek", this.0)?;
    match sought(now.position, now.data.length, by.0, origin.0) {
        Ok(position) => {
            ctx.dll_mut().memory.positions.insert(this.0, position);
            Ok(put_optional(ctx, out.get(), &[position, 0])?.err().unwrap_or(Reply::Return(S_OK)))
        }
        Err(answer) => Ok(Reply::Return(answer)),
    }
}

/// IStream::SetSize。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。取れないヒープは `Unsupported`
/// - 後: 長さを下の 32 ビットの数にして S_OK。位置は変えない @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`resize`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, DataLength, Offset)) -> Result<Reply, End>)]
fn set_size(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, size, _above): (ComObject, DataLength, Offset)) -> Result<Reply, End> {
    const API: &str = "IStream::SetSize";
    let now = stream(ctx, API, this.0)?;
    resize(ctx, API, now.id, size.0)?;
    Ok(Reply::Return(S_OK))
}

/// IStream::CopyTo。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。この流れでないか自分自身の行き先、長さを越えた位置から写す数、取れないヒープは `Unsupported`。書けない出力先はアクセス違反の答え
/// - 後: 今の位置から [`copyable`] のバイトを行き先の今の位置に書き、二つの位置を進め、数を NULL でない出力先に 64 ビットで書いて S_OK @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 二つの流れを変えた後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, DataLength, Offset, Va, Va)) -> Result<Reply, End>)]
fn copy_to(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, target, count, above, read_out, written_out): (ComObject, Va, DataLength, Offset, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::CopyTo";
    let now = stream(ctx, API, this.0)?;
    if target.get() == this.0 || ctx.dll().memory.streams.counted_value(target.get()).is_none() {
        return Err(unsupported(API, ShlwapiCase::OtherCopyTarget));
    }
    let count = copyable(now.position, now.data.length, count.0, above.0).ok_or(unsupported(API, ShlwapiCase::CopyBeyondStream))?;
    let bytes = take_bytes(ctx, API, this.0, count)?;
    append(ctx, API, target.get(), &bytes)?;
    let done = [u32::try_from(bytes.len()).map_err(|_| state("写した数"))?, 0];
    if let Err(raise) = put_optional(ctx, read_out.get(), &done)? {
        return Ok(raise);
    }
    Ok(put_optional(ctx, written_out.get(), &done)?.err().unwrap_or(Reply::Return(S_OK)))
}

/// IStream::Commit。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 何もせず S_OK @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Flags)) -> Result<Reply, End>)]
fn commit(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, _flags): (ComObject, Flags)) -> Result<Reply, End> {
    stream(ctx, "IStream::Commit", this.0)?;
    Ok(Reply::Return(Plain::Commit.answer()))
}

/// IStream::Revert。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 何もせず E_NOTIMPL @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject,)) -> Result<Reply, End>)]
fn revert(ctx: &mut Ctx<'_, '_, Shlwapi>, (this,): (ComObject,)) -> Result<Reply, End> {
    stream(ctx, "IStream::Revert", this.0)?;
    Ok(Reply::Return(Plain::Revert.answer()))
}

/// IStream::LockRegion。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 何もせず E_NOTIMPL @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Reply, End>)]
fn lock_region(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, _at, _at_above, _size, _size_above, _kind): (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Reply, End> {
    stream(ctx, "IStream::LockRegion", this.0)?;
    Ok(Reply::Return(Plain::LockRegion.answer()))
}

/// IStream::UnlockRegion。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 何もせず E_NOTIMPL @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Reply, End>)]
fn unlock_region(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, _at, _at_above, _size, _size_above, _kind): (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Reply, End> {
    stream(ctx, "IStream::UnlockRegion", this.0)?;
    Ok(Reply::Return(Plain::UnlockRegion.answer()))
}

/// IStream::Stat。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`、NULL の出力先は `Unsupported`。書けない出力先はアクセス違反の答え
/// - 後: STATSTG に、STGTY_STREAM・長さ・STGM_READWRITE と、他は 0 (名前は NULL) を書いて S_OK。旗は見ない @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
fn stat(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IStream::Stat";
    let now = stream(ctx, API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, ShlwapiCase::NullStreamOut));
    }
    let words = [0, STGTY_STREAM, now.data.length, 0, 0, 0, 0, 0, 0, 0, STGM_READWRITE, 0, 0, 0, 0, 0, 0, 0];
    Ok(put_optional(ctx, out.get(), &words)?.err().unwrap_or(Reply::Return(S_OK)))
}

/// IStream::Clone。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`、NULL の出力先は `Unsupported`。書けない出力先はアクセス違反の答え
/// - 後: 同じ中身を分け合い同じ位置の、参照 1 の流れを書いて S_OK @test(sake::guests memstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va)) -> Result<Reply, End>)]
fn twin(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Clone";
    let now = stream(ctx, API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, ShlwapiCase::NullStreamOut));
    }
    let other = open(ctx, API, now.id, now.position)?;
    Ok(put_optional(ctx, out.get(), &[other])?.err().unwrap_or(Reply::Return(S_OK)))
}

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 1] = [
    &MEMORY_STREAM,
];
