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

mod answers;
use answers::{Face, face, Plain, sought, readable, copyable, written};
mod methods;
use methods::{query_interface, add_ref, release, read, write, seek, set_size, copy_to, commit, revert, lock_region, unlock_region, stat, twin};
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
use sake_kernel32::codepage::{Length, read_bytes};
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
const IID_ISEQUENTIALSTREAM: [u8; 16] = guid(0x0C733A30_2A1C_11CE_ADE5_00AA0044773D);
const IID_ISTREAM: [u8; 16] = guid(0x0000000C_0000_0000_C000_000000000046);
const IID_IMARSHAL: [u8; 16] = guid(0x00000003_0000_0000_C000_000000000046);
const IID_IAGILEOBJECT: [u8; 16] = guid(0x94EA2B94_E9CC_49E0_C0FF_EE64CA8F5B90);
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
    positions: sake_ordered::BTreeMap<u32, u32>,
    /// 中身の番号から、中身へ。
    #[save(3)]
    data: sake_ordered::BTreeMap<u32, Data>,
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

impl Plain {
    /// 流れの関数の答え。
    ///
    /// # 契約
    /// - 後: Commit だけが S_OK、他は E_NOTIMPL @kani(mem_stream_plain) @test(sake::guests memstream::the_default_host_matches_windows)
    const fn answer(self) -> u32 {
        match self {
            Plain::Commit => S_OK,
            Plain::Revert | Plain::LockRegion | Plain::UnlockRegion => E_NOTIMPL,
        }
    }
}

/// `this` の流れの今。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 中身の番号・位置・中身 @test(sake::guests memstream::the_default_host_matches_windows)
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
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, u32) -> Result<(), End>)]
fn resize(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, id: u32, length: u32) -> Result<(), End> {
    let mut data = *ctx.dll().memory.data.get(&id).ok_or(state("メモリの流れの中身"))?;
    if length > data.capacity {
        let wished = data.capacity.saturating_mul(2).max(length);
        let (block, capacity) = match ctx.heap_alloc(wished)? {
            Some(block) => (block, wished),
            None => (ctx.heap_alloc(length)?.ok_or(unsupported(api, ShlwapiCase::OutOfHeap))?, length),
        };
        let bytes = contents(ctx, api, data.block, data.length)?;
        store(ctx, api, block, &bytes)?;
        ctx.heap_return(data.block, "メモリの流れの伸ばす前のブロック")?;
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
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, &[u8]) -> Result<(), End>)]
fn store(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, to: u32, bytes: &[u8]) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(to), bytes).or_unsupported(api, ShlwapiCase::OutOfHeap)
}

/// 流れ `this` の今の位置に `bytes` を書く。
///
/// # 契約
/// - 拒む: この流れでないポインタ、取れないヒープ、0x7FFFFFFF を越える位置は `End`
/// - 後: 今の位置に `bytes` があり、位置はその終わり @test(sake::guests memstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 長さを変えた後で止まる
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
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (Va, DataLength)) -> Result<Reply, End>)]
fn sh_create_mem_stream(ctx: &mut Ctx<'_, '_, Shlwapi>, (from, size): (Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "SHCreateMemStream";
    let bytes = contents(ctx, API, from.get(), if from.get() == 0 { 0 } else { size.0 })?;
    let length = u32::try_from(bytes.len()).map_err(|_| unsupported(API, ShlwapiCase::OutOfHeap))?;
    let capacity = length.max(FIRST_CAPACITY);
    let block = ctx.heap_alloc(capacity)?.ok_or(unsupported(API, ShlwapiCase::OutOfHeap))?;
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

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 1] = [
    &MEMORY_STREAM,
];
