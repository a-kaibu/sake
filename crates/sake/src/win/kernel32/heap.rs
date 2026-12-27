//! ヒープ (kernel32 の `GetProcessHeap`・`HeapAlloc`・`HeapReAlloc`・`HeapSize`・`HeapFree`・`HeapCreate`・
//! `HeapDestroy`・`HeapSetInformation`・`HeapCompact`・`HeapValidate`)。
//!
//! ブロックの覚えはホストに置き、ゲストのメモリには中身だけを置く。領域は 1 MiB ずつ (それより
//! 大きい要求はその大きさで) 取り、ブロックは 8 バイト (x64 のプログラムは 16 バイト) の境に揃える (Windows 実機の
//! ヒープと同じ揃え。guest/heap.golden・guest/x64locks.golden)。FreeType の Windows の ftsystem.c は、プロセスのヒープに
//! 確保・伸縮・解放を頼む。
//!
//! 置き場所の覚え ([`Heap`]) は `sake-kernel32-core` にあり、ブロックごとに、ゲストが頼んだ大きさ (`HeapSize` が返す数) と、
//! 内部で [`align`] の倍数に揃えた確保容量を別の型で覚える。HEAP_ZERO_MEMORY の伸長が 0 にする範囲は
//! 頼んだ大きさで決まり、容量が変わらない伸長でも `[前の大きさ, 新しい大きさ)` を 0 にする。
//!
//! `HeapCreate` のヒープは、64 KiB の境の区画の先頭をハンドルにし (guest/heapcreate.golden の create.low)、
//! 先頭のページはヒープの見出しとしてブロックに使わない。区画は予約し、確定するのは初めの大きさ (ページに
//! 切り上げ、少なくとも 1 ページ) だけ。区画の長さは、伸びるヒープ (最大の大きさが 0) なら初めの大きさを
//! 64 KiB に切り上げて 64 KiB 足した長さ、伸びないヒープなら最大の大きさ (と初めの大きさの大きい方)。空いた
//! 範囲が足りなければ、確定した範囲の後ろに「容量 + 見出し」をページに切り上げた分を確定して足す
//! (Windows 実機の区画の確定と予約の長さ: guest/heapcommit.golden)。予約の残りでも足りなければ、伸びるヒープは
//! プロセスのヒープと同じく領域を足し、伸びないヒープは NULL と ERROR_NOT_ENOUGH_MEMORY (fixed.over)。
//! `HeapDestroy` は全ての領域を返す。

use sake_geom::Span;
use sake_save::Save;
use crate::win::args::{DataLength, Flags, HeapHandle};
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use sake_ordered::BTreeMap;
use sake_kernel32_core::memory::heap::{Align, Block, Heap};

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::{PAGE, PageLen, Va, align_up, host_len};
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::kernel32::dynamic::lock::Lock;
use crate::win::word::Word;

pub(super) mod information;
mod serial;
use self::serial::serialized;
pub use self::serial::serialized_process;

/// ヒープの関数。
pub static APIS: [Api; 12] = [
    api!(Kernel32, "GetProcessHeap", portable get_process_heap),
    api!(Kernel32, "HeapAlloc", heap_alloc),
    api!(Kernel32, "HeapReAlloc", heap_re_alloc),
    api!(Kernel32, "HeapSize", heap_size),
    api!(Kernel32, "HeapFree", portable heap_free),
    api!(Kernel32, "HeapCreate", heap_create),
    api!(Kernel32, "HeapDestroy", portable heap_destroy),
    api!(Kernel32, "HeapCompact", heap_compact),
    api!(Kernel32, "HeapValidate", heap_validate),
    api!(Kernel32, "HeapLock", serial::heap_lock),
    api!(Kernel32, "HeapUnlock", serial::heap_unlock),
    api!(Kernel32, "HeapWalk", serial::heap_walk),
];

/// プロセスのヒープのハンドル (Windows 実機と同じく、ゲストが値を比べる以外に使わない数)。
const PROCESS_HEAP: u32 = 0x0001_0000;
/// HEAP_NO_SERIALIZE・HEAP_ZERO_MEMORY。
const HEAP_NO_SERIALIZE: u32 = 0x0000_0001;
/// 確保の失敗を例外で知らせる。
const HEAP_GENERATE_EXCEPTIONS: u32 = 0x0000_0004;
const HEAP_ZERO_MEMORY: u32 = 0x0000_0008;
/// `HeapCompact` の答えを変えないと測った旗 (guest/heapcompact.golden の flags.*)。
const COMPACT_FLAGS: u32 = 0x8004_001F;
/// ブロックの揃えと、Windows がブロックの前に置く見出しの長さ: 二つの語 (32 ビットのプログラムは 8 バイト、x64 は 16 バイト)。
///
/// # 契約
/// - 後: 語の長さの 2 倍 @kani(heap_block_rules) @test(sake::guests x64locks::the_default_host_matches_windows)
const fn align(word: Word) -> Align {
    match word {
        Word::Narrow => Align::Eight,
        Word::Wide => Align::Sixteen,
    }
}

/// 一度に取る領域の大きさ。
const CHUNK: u32 = 1024 * 1024;
/// HeapCreate のヒープの見出し (区画の先頭のページ、ブロックに使わない)。
const HEADER: u32 = PAGE;
/// 伸びるヒープの初めの区画で、初めの大きさ (64 KiB に切り上げ) の後ろに予約する長さ。
const GROWABLE_RESERVE: u32 = 0x1_0000;
/// 伸びるヒープの初めの区画の確保の粒度。
const GRANULE: u32 = 0x1_0000;

/// `HeapCreate` で作ったヒープの初めの区画の、確定した範囲の終わりと予約の終わり。
#[derive(Debug, Clone, Copy, Save)]
struct Reserved {
    /// 確定した範囲の終わり (ページの境)。
    #[save(1)]
    committed: u32,
    /// 区画の終わり。
    #[save(2)]
    end: u32,
}

/// `HeapCreate` で作ったヒープの一つ。
#[derive(Debug, Save)]
struct Made {
    /// ブロックの覚え。
    #[save(1)]
    heap: Heap,
    /// 確保した領域の先頭 (初めの区画が先頭、ハンドル)。
    #[save(2)]
    regions: Vec<u32>,
    /// 伸びるか (最大の大きさが 0)。
    #[save(3)]
    growable: bool,
    /// HEAP_GENERATE_EXCEPTIONS で作ったか (確保の失敗を NULL でなく例外で知らせる)。
    #[save(4)]
    raises: bool,
    /// 初めの区画の確定と予約。
    #[save(5)]
    reserved: Reserved,
    /// HEAP_NO_SERIALIZE で作ったか (HeapLock は成功するが、他のスレッドの呼び出しは待たない)。
    #[save(6, absent = false)]
    unserialized: bool,
}

/// プロセスのヒープと、`HeapCreate` で作ったヒープ (ハンドル、初めの区画の先頭からヒープへ)。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Heaps {
    #[save(1)]
    process: Heap,
    #[save(2)]
    made: BTreeMap<u32, Made>,
    /// ヒープのハンドルから、HeapLock の錠と、それを待つスレッド。
    #[save(3, absent = BTreeMap::new())]
    locks: BTreeMap<u32, Lock>,
}

impl Heaps {
    /// プロセスのヒープの使っているブロック `start` を解放する。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
    /// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.process
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub(in crate::win::kernel32) fn release_block(&mut self, start: u32) -> bool {
        self.process.free(start)
    }

    /// ヒープ `which` のブロックの覚えと、伸びるか。
    ///
    /// # 契約
    /// - 拒む: 作ったヒープの無いハンドルなら `End` (呼ぶ側が確かめてある内部の不変条件の違反)
    /// - 後: ヒープの覚えと伸びるか @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
    /// - 変える: self.process, self.made
    /// - 失敗: 何も変えない
    fn get(&mut self, which: Which) -> Result<(&mut Heap, bool), End> {
        match which {
            Which::Process => Ok((&mut self.process, true)),
            Which::Made(handle) => self.made.get_mut(&handle).map(|made| (&mut made.heap, made.growable)).ok_or(crate::win::state("作ったヒープでない")),
        }
    }
}

/// どのヒープか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    /// プロセスのヒープ。
    Process,
    /// `HeapCreate` で作ったヒープ (ハンドル)。
    Made(u32),
}

/// ブロック `block` をヒープ `which` から取る。空いた範囲が足りなければ、伸びるヒープなら領域を足す。取れなければ `None`。
///
/// # 契約
/// - 拒む: 伸びないヒープで足りないか、領域を確保できなければ `None` (ヒープは前のまま)
/// - 後: 新しいブロックの先頭。足した領域は読み書きできる @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 場所を探して確保する途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Which, Block) -> Result<Option<u32>, End>)]
fn allocate_in(ctx: &mut Ctx<'_, '_, Kernel32>, which: Which, block: Block) -> Result<Option<u32>, End> {
    let (heap, growable) = ctx.dll_mut().heaps.get(which)?;
    if let Some(start) = heap.take(block) {
        return Ok(Some(start));
    }
    if let Which::Made(handle) = which
        && let Some(start) = commit_more(ctx, handle, block)?
    {
        return Ok(Some(start));
    }
    if !growable {
        return Ok(None);
    }
    let Some(chunk) = PageLen::covering(block.capacity().max(CHUNK)) else { return Ok(None) };
    let Ok(base) = needs::allocate(ctx, chunk, crate::win::kernel32::vm::Origin::Heap)? else { return Ok(None) };
    if let Which::Made(handle) = which
        && let Some(made) = ctx.dll_mut().heaps.made.get_mut(&handle)
    {
        made.regions.push(base.get());
    }
    let (heap, _) = ctx.dll_mut().heaps.get(which)?;
    heap.add_region(Span { start: base.get(), len: chunk.get() });
    Ok(heap.take(block))
}

/// 作ったヒープ `handle` の初めの区画で、確定した範囲の後ろに「容量 + 見出し」をページに切り上げた分を確定して
/// 空いた範囲に足し、ブロック `block` を取る。予約の残りが足りないか、確定できなければ `None`。
///
/// # 契約
/// - 拒む: 作ったヒープの無いハンドルなら `End`。予約の残りが足りないか、資源が足りなければ `None` (ヒープは前のまま)
/// - 後: 確定した範囲を伸ばし、その分を空いた範囲に足して、ブロックの先頭を返す @test(sake::guests heapcommit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確定する途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Block) -> Result<Option<u32>, End>)]
fn commit_more(ctx: &mut Ctx<'_, '_, Kernel32>, handle: u32, block: Block) -> Result<Option<u32>, End> {
    let reserved = ctx.dll().heaps.made.get(&handle).ok_or(crate::win::state("作ったヒープでない"))?.reserved;
    let Some(len) = block.capacity().checked_add(align(needs::word(ctx)).bytes()).and_then(|need| align_up(need, sake_mem::guest::To(PAGE))) else { return Ok(None) };
    if reserved.end.saturating_sub(reserved.committed) < len {
        return Ok(None);
    }
    if needs::commit_reserved(ctx, reserved.committed, len)?.is_err() {
        return Ok(None);
    }
    let made = ctx.dll_mut().heaps.made.get_mut(&handle).ok_or(crate::win::state("作ったヒープでない"))?;
    made.reserved.committed = reserved.committed.saturating_add(len);
    made.heap.release(Span { start: reserved.committed, len });
    Ok(made.heap.take(block))
}

/// ゲストのメモリの範囲を 0 にする。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<(), End>)]
fn zero(ctx: &mut Ctx<'_, '_, Kernel32>, start: u32, len: u32) -> Result<(), End> {
    let bytes = vec![0u8; host_len(len)];
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(start), &bytes).or_fault()?.map_err(|_| crate::win::state("ヒープの領域へ書けない"))
}

/// ヒープ `which` から `size` バイトのブロックを取る (`zeroed` なら中身を 0 にする)。
///
/// # 契約
/// - 拒む: 作ったヒープの無いハンドルなら `End`。取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさ `size` のブロックの先頭 @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Which, u32, bool) -> Result<Option<u32>, End>)]
fn alloc_in(ctx: &mut Ctx<'_, '_, Kernel32>, which: Which, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    let Some(block) = Block::new(size, align(needs::word(ctx))) else { return Ok(None) };
    let Some(start) = allocate_in(ctx, which, block)? else { return Ok(None) };
    if zeroed {
        zero(ctx, start, size)?;
    }
    Ok(Some(start))
}

/// プロセスのヒープから `size` バイトのブロックを取る ([`alloc_in`])。Global と Local のメモリが使う。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさ `size` のブロックの先頭 @test(the_heap_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, bool) -> Result<Option<u32>, End>)]
pub fn alloc_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    alloc_in(ctx, Which::Process, size, zeroed)
}

/// ヒープ `which` の使っているブロックの頼まれた大きさ。
///
/// # 契約
/// - 拒む: ヒープが無いか、使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn size_in(ctx: &Ctx<'_, '_, Kernel32>, which: Which, start: u32) -> Option<u32> {
    let heap = match which {
        Which::Process => &ctx.dll().heaps.process,
        Which::Made(handle) => &ctx.dll().heaps.made.get(&handle)?.heap,
    };
    heap.block(start).map(Block::size)
}

/// プロセスのヒープの使っているブロックの頼まれた大きさ ([`size_in`])。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(the_heap_scenario_translated_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[must_use]
pub fn size_of(ctx: &Ctx<'_, '_, Kernel32>, start: u32) -> Option<u32> {
    size_in(ctx, Which::Process, start)
}

/// ヒープ `which` の使っているブロックを解放する。
///
/// # 契約
/// - 拒む: 作ったヒープの無いハンドルなら `End`。使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Which, u32) -> Result<bool, End>)]
fn free_in(ctx: &mut Ctx<'_, '_, Kernel32>, which: Which, start: u32) -> Result<bool, End> {
    let (heap, _) = ctx.dll_mut().heaps.get(which)?;
    Ok(heap.free(start))
}

/// プロセスのヒープの使っているブロックを解放する ([`free_in`])。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[must_use = "使っているブロックでなければ何も変えていない"]
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> bool)]
pub(crate) fn free_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: u32) -> bool {
    ctx.dll_mut().heaps.release_block(start)
}

/// プロセスのヒープから `what` のために取ったブロック `start` を返す。
///
/// # 契約
/// - 前: `start` は [`alloc_bytes`] が返して空けていないブロック @caller
/// - 拒む: ゲストが先に解放していれば内部の不変条件の違反
/// - 後: ブロックを空いた範囲に戻した @test(sake::guests asmps10::the_default_host_matches_windows) @test(sake::guests gdippen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックでなければ止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, &str) -> Result<(), End>)]
pub fn return_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: u32, what: &'static str) -> Result<(), End> {
    if free_bytes(ctx, start) { Ok(()) } else { Err(crate::win::state(what)) }
}

/// ヒープ `which` の使っているブロックを `size` バイトに伸縮する。容量が足りるか後ろが空いていればその場で、他は
/// `may_move` なら同じヒープの新しいブロックへ前の中身 (前に頼まれた大きさと `size` の小さい方) を写して前を
/// 解放する。`zeroed` なら `[前に頼まれた大きさ, size)` を 0 にする。
///
/// # 契約
/// - 前: `start` はそのヒープの使っているブロックの先頭 @caller
/// - 拒む: 使っているブロックでなければ `End`。その場で伸ばせず動かせない (`may_move` でない) か、
///   確保できなければ `None` (前のブロックは残る)
/// - 後: 伸縮したブロックの先頭 @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Which, u32, u32, bool, bool) -> Result<Option<u32>, End>)]
fn resize_in(ctx: &mut Ctx<'_, '_, Kernel32>, which: Which, start: u32, size: u32, zeroed: bool, may_move: bool) -> Result<Option<u32>, End> {
    let word = needs::word(ctx);
    let (heap, _) = ctx.dll_mut().heaps.get(which)?;
    let old = heap.block(start).ok_or(crate::win::state("ヒープのブロックでない"))?;
    let Some(new) = Block::new(size, align(word)) else { return Ok(None) };
    let target = if heap.resize_in_place(start, new).ok_or(crate::win::state("ヒープのブロックでない"))? {
        start
    } else if !may_move {
        return Ok(None);
    } else {
        let Some(moved) = allocate_in(ctx, which, new)? else { return Ok(None) };
        let mut bytes = vec![0u8; host_len(old.size().min(size))];
        abi::read_into(ctx.process(), ctx.env(), Va::new(start), &mut bytes)
            .and_then(|()| abi::write_bytes(ctx.process(), ctx.env(), Va::new(moved), &bytes))
            .or_fault()?
            .map_err(|_| crate::win::state("ヒープの領域を写せない"))?;
        ctx.dll_mut().heaps.get(which)?.0.free(start);
        moved
    };
    if zeroed && size > old.size() {
        zero(ctx, target.saturating_add(old.size()), size.saturating_sub(old.size()))?;
    }
    Ok(Some(target))
}

/// プロセスのヒープの使っているブロックを伸縮する ([`resize_in`])。Global と Local のメモリが使う。
///
/// # 契約
/// - 前: `start` はプロセスのヒープの使っているブロックの先頭 @caller
/// - 拒む: 使っているブロックでなければ `End`。その場で伸ばせず動かせないか、確保できなければ `None` (前のブロックは残る)
/// - 後: 伸縮したブロックの先頭 @test(the_heap_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, Resizing) -> Result<Option<u32>, End>)]
pub fn resize_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: Va, resizing: Resizing) -> Result<Option<u32>, End> {
    resize_in(ctx, Which::Process, start.get(), resizing.size, resizing.zeroed, resizing.may_move)
}

/// ブロックの伸縮の仕方。
#[derive(Clone, Copy, Debug)]
pub struct Resizing {
    /// 新しい大きさ。
    pub size: u32,
    /// 伸びた分を 0 で埋める。
    pub zeroed: bool,
    /// その場で伸ばせなければ移してよい。
    pub may_move: bool,
}

/// どの DLL も使う、プロセスのヒープ。
impl<D: DllState> Ctx<'_, '_, D> {
    /// プロセスのヒープから `size` バイトのブロックを取る。中身は前に使ったまま ([`alloc_bytes`])。
    ///
    /// # 契約
    /// - 拒む: 取れなければ `None` (ヒープは前のまま)
    /// - 後: 頼まれた大きさのブロックの先頭 @test(sake::guests bstr::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 領域を足す途中で止まる
    ///
    /// 篩型で絞らない: 大きさはどの値でも (ヒープに頼むだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Option<u32>, End>)]
    pub fn heap_alloc(&mut self, size: u32) -> Result<Option<u32>, End> {
        alloc_bytes(&mut self.base(), size, false)
    }

    /// プロセスのヒープから `size` バイトのブロックを取り、0 で埋める ([`alloc_bytes`])。
    ///
    /// # 契約
    /// - 拒む: 取れなければ `None` (ヒープは前のまま)
    /// - 後: 頼まれた大きさの、0 で埋めたブロックの先頭 @test(sake::guests samake::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 領域を足す途中で止まる
    ///
    /// 篩型で絞らない: 大きさはどの値でも (ヒープに頼むだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Option<u32>, End>)]
    pub fn heap_alloc_zeroed(&mut self, size: u32) -> Result<Option<u32>, End> {
        alloc_bytes(&mut self.base(), size, true)
    }

    /// プロセスのヒープの使っているブロック `start` の、頼まれた大きさ ([`size_of`])。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `None`
    /// - 後: 最後に頼まれた大きさ @test(sake::guests sidcheck::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    pub fn heap_size(&mut self, start: u32) -> Option<u32> {
        size_of(&self.base(), start)
    }

    /// プロセスのヒープの使っているブロック `start` を、中身を保って `len` バイトへ伸縮する ([`resize_bytes`])。
    ///
    /// # 契約
    /// - 前: `start` は使っているブロックの先頭 @caller
    /// - 拒む: 確保できなければ `None` (前のブロックは残る)
    /// - 後: 伸縮したブロックの先頭 @test(sake::guests bstr::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 新しいブロックを取った後で写す途中で止まる
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (ヒープに頼むだけ)
    #[flux_rs::spec(fn(&mut Self, Span<u32>) -> Result<Option<u32>, End>)]
    pub fn heap_resize(&mut self, Span { start, len }: Span<u32>) -> Result<Option<u32>, End> {
        resize_bytes(&mut self.base(), Va::new(start), Resizing { size: len, zeroed: false, may_move: true })
    }

    /// ゲストの渡した番地 `start` がプロセスのヒープのブロックなら返す ([`free_bytes`])。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
    /// - 後: ブロックを空いた範囲に戻して `true` @test(sake::guests bstr::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[must_use = "ブロックでない番地の答え方は API ごとに違う。自分で取ったブロックは heap_return で返す"]
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    pub fn heap_free(&mut self, start: u32) -> bool {
        free_bytes(&mut self.base(), start)
    }

    /// `what` のために自分で取ったブロック `start` を返す ([`return_bytes`])。
    ///
    /// # 契約
    /// - 前: `start` は [`Ctx::heap_alloc`] が返して空けていないブロック @caller
    /// - 拒む: 使っているブロックでなければ内部の不変条件の違反
    /// - 後: ブロックを空いた範囲に戻した @test(sake::guests gdippen::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — ブロックでなければ止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &str) -> Result<(), End>)]
    pub fn heap_return(&mut self, start: u32, what: &'static str) -> Result<(), End> {
        return_bytes(&mut self.base(), start, what)
    }
}

/// ハンドルの指すヒープと、扱える旗か。
///
/// # 契約
/// - 拒む: プロセスのヒープでも作ったヒープでもない、HEAP_NO_SERIALIZE・HEAP_ZERO_MEMORY 以外の旗なら `End`
/// - 後: ハンドルの指すヒープ @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn check(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, heap: u32, flags: u32) -> Result<Which, End> {
    if !accepted_flags(flags) {
        return Err(unsupported(api, Kernel32Case::OtherHeapFlags));
    }
    if heap == PROCESS_HEAP {
        return Ok(Which::Process);
    }
    if ctx.dll().heaps.made.contains_key(&heap) {
        return Ok(Which::Made(heap));
    }
    Err(unsupported(api, Kernel32Case::NotProcessOrCreatedHeap))
}

/// ブロックの操作で扱う旗か (HEAP_NO_SERIALIZE と HEAP_ZERO_MEMORY だけ)。
///
/// # 契約
/// - 後: 他のビットが 0 なら真 @kani(heap_block_rules)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
const fn accepted_flags(flags: u32) -> bool {
    flags & !(HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY) == 0
}

/// プロセスのヒープのハンドル (いつも同じ)。
const fn get_process_heap(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(PROCESS_HEAP))
}

/// # 契約
/// - 拒む: [`check`] の拒むヒープと旗なら `End`
/// - 後: 8 バイトの境の、少なくとも `size` バイトのブロックを返す (HEAP_ZERO_MEMORY なら中身は 0)。確保できなければ (伸びないヒープで足りなければ) ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HeapHandle, Flags, DataLength)) -> Result<Reply, End>)]
fn heap_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, size): (HeapHandle, Flags, DataLength)) -> Result<Reply, End> {
    let which = check(ctx, "HeapAlloc", heap.0, flags.0)?;
    if let Some(reply) = serialized(ctx, heap.0, flags.0)? {
        return Ok(reply);
    }
    if let Some(start) = alloc_in(ctx, which, size.0, flags.0 & HEAP_ZERO_MEMORY != 0)? {
        return Ok(Reply::Return(start));
    }
    refuse_raising(ctx, "HeapAlloc", which)?;
    ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0)
}

/// # 契約
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでない (NULL を含む) なら `End`
/// - 後: ブロックを `size` バイトに伸縮して先頭を返す。容量が足りるか後ろが空いていればその場で、他は同じヒープの新しいブロックへ前の中身 (前に頼まれた大きさと `size` の小さい方) を写して前を解放する。頼まれた大きさは縮めても覚え、HEAP_ZERO_MEMORY なら `[前に頼まれた大きさ, size)` を 0 にする (容量が変わらなくても)。確保できなければ ERROR_NOT_ENOUGH_MEMORY で NULL (前のブロックは残る) @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HeapHandle, Flags, Va, DataLength)) -> Result<Reply, End>)]
fn heap_re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block, size): (HeapHandle, Flags, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "HeapReAlloc";
    let which = check(ctx, API, heap.0, flags.0)?;
    if let Some(reply) = serialized(ctx, heap.0, flags.0)? {
        return Ok(reply);
    }
    if size_in(ctx, which, block.get()).is_none() {
        return Err(unsupported(API, Kernel32Case::NotThisHeapBlock));
    }
    if let Some(target) = resize_in(ctx, which, block.get(), size.0, flags.0 & HEAP_ZERO_MEMORY != 0, true)? {
        return Ok(Reply::Return(target));
    }
    refuse_raising(ctx, API, which)?;
    ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0)
}

/// # 契約
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでない (NULL を含む) なら `End`
/// - 後: ブロックに最後に頼まれた大きさ (容量ではない) を返す @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HeapHandle, Flags, Va)) -> Result<Reply, End>)]
fn heap_size(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (HeapHandle, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "HeapSize";
    let which = check(ctx, API, heap.0, flags.0)?;
    let size = size_in(ctx, which, block.get()).ok_or(unsupported(API, Kernel32Case::NotThisHeapBlock))?;
    Ok(Reply::Return(size))
}

/// # 契約
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでないなら `End`
/// - 後: NULL なら何もせず TRUE。他はブロックを解放して TRUE @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HeapHandle, Flags, Va)) -> Result<Reply, End>)]
fn heap_free(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (HeapHandle, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "HeapFree";
    let which = check(ctx, API, heap.0, flags.0)?;
    if let Some(reply) = serialized(ctx, heap.0, flags.0)? {
        return Ok(reply);
    }
    if block.get() == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if size_in(ctx, which, block.get()).is_none() {
        return Err(unsupported(API, Kernel32Case::NotThisHeapBlock));
    }
    free_in(ctx, which, block.get())?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`check`] の拒むヒープと旗なら `End`
/// - 後: NULL (ヒープの全体) かヒープの使っているブロックの先頭なら TRUE、ブロックの途中・他のヒープのブロック・解放したブロックは FALSE。最後のエラーは変えない (guest/kernmisc.golden の heap.*) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HeapHandle, Flags, Va)) -> Result<Reply, End>)]
fn heap_validate(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (HeapHandle, Flags, Va)) -> Result<Reply, End> {
    let which = check(ctx, "HeapValidate", heap.0, flags.0)?;
    if let Some(reply) = serialized(ctx, heap.0, flags.0)? {
        return Ok(reply);
    }
    let sound = block.get() == 0 || size_in(ctx, which, block.get()).is_some();
    Ok(Reply::Return(if sound { TRUE } else { FALSE }))
}

/// 確保に失敗したヒープが HEAP_GENERATE_EXCEPTIONS で作ったものなら、その例外 (記録の中身を Windows で
/// 測っていない) を扱わない使い方として止める。
fn refuse_raising(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, which: Which) -> Result<(), End> {
    match which {
        Which::Made(handle) if ctx.dll().heaps.made.get(&handle).is_some_and(|made| made.raises) => Err(unsupported(api, Kernel32Case::HeapFailureException)),
        Which::Made(_) | Which::Process => Ok(()),
    }
}

/// # 契約
/// - 拒む: HEAP_NO_SERIALIZE・HEAP_GENERATE_EXCEPTIONS 以外の選択、1 ページ以下の伸びないヒープ、区画を取れなければ `End`
/// - 後: 64 KiB の境の区画を予約して初めの大きさ (ページに切り上げ、少なくとも 1 ページ) を確定し、その先頭をハンドルにして返す (最後のエラーは変えない)。HEAP_GENERATE_EXCEPTIONS は覚えるだけで、確保が成功する間の答えを変えない (guest/heapcreate.golden の raises)。先頭のページはブロックに使わない。最大の大きさが 0 なら初めの大きさを 64 KiB に切り上げて 64 KiB 足した区画の伸びるヒープ、他は初めの大きさと最大の大きい方の区画だけの伸びないヒープ @test(sake::guests heapcreate::the_default_host_matches_windows) @test(sake::guests heapcommit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を確定する途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, DataLength, DataLength)) -> Result<Reply, End>)]
fn heap_create(ctx: &mut Ctx<'_, '_, Kernel32>, (options, initial, maximum): (Flags, DataLength, DataLength)) -> Result<Reply, End> {
    const API: &str = "HeapCreate";
    if options.0 & !(HEAP_NO_SERIALIZE | HEAP_GENERATE_EXCEPTIONS) != 0 {
        return Err(unsupported(API, Kernel32Case::OtherHeapOption));
    }
    let growable = maximum.0 == 0;
    let over = || unsupported(API, Kernel32Case::SizeOver32Bits);
    let commit = align_up(initial.0, sake_mem::guest::To(PAGE)).ok_or_else(over)?.max(HEADER);
    let len = if growable {
        align_up(initial.0, sake_mem::guest::To(GRANULE)).and_then(|granules| granules.checked_add(GROWABLE_RESERVE)).ok_or_else(over)?
    } else {
        align_up(initial.0.max(maximum.0), sake_mem::guest::To(PAGE)).ok_or_else(over)?
    };
    if !growable && len <= HEADER {
        return Err(unsupported(API, Kernel32Case::FixedHeapUnderOnePage));
    }
    let base = needs::reserve_committing(ctx, len, commit, crate::win::kernel32::vm::Origin::CreatedHeap)?.map_err(|_| unsupported(API, Kernel32Case::SlotsExhausted))?;
    let mut heap = Heap::default();
    if commit > HEADER {
        heap.release(Span { start: base.get().saturating_add(HEADER), len: commit.saturating_sub(HEADER) });
    }
    let reserved = Reserved { committed: base.get().saturating_add(commit), end: base.get().saturating_add(len) };
    ctx.dll_mut().heaps.made.insert(base.get(), Made { heap, regions: vec![base.get()], growable, raises: options.0 & HEAP_GENERATE_EXCEPTIONS != 0, reserved, unserialized: options.0 & HEAP_NO_SERIALIZE != 0 });
    Ok(Reply::Return(base.get()))
}

/// # 契約
/// - 拒む: 作ったヒープでない (プロセスのヒープを含む) なら `End`
/// - 後: ヒープの全ての領域を返して覚えを消し、TRUE を返す (最後のエラーは変えない) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を返す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HeapHandle,)) -> Result<Reply, End>)]
fn heap_destroy(ctx: &mut Ctx<'_, '_, Kernel32>, (heap,): (HeapHandle,)) -> Result<Reply, End> {
    serial::destroyed(ctx, heap.0)?;
    let made = ctx.dll_mut().heaps.made.remove(&heap.0).ok_or(unsupported("HeapDestroy", Kernel32Case::NotCreatedHeap))?;
    for region in made.regions {
        needs::release(ctx, Va::new(region))?;
    }
    Ok(Reply::Return(TRUE))
}

/// 空いた範囲は解放のたびに隣とつないであるので、まとめる仕事は残っていない。答えはヒープの中身から決まり、
/// Windows の答えとは見出しと区画の並びの分だけ違う (実機でも実行のたびに変わる)。
///
/// # 契約
/// - 拒む: 作ったヒープでもプロセスのヒープでもないハンドル、測っていない旗、空きの全く無いヒープ (実機は見出しの分で 0 にならない) なら `End`
/// - 後: 空いた範囲と、初めの区画の確定していない残りの、一番長いもののバイト数。どのブロックも動かさず、最後のエラーは変えない @test(sake::guests heapcompact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HeapHandle, Flags)) -> Result<Reply, End>)]
fn heap_compact(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags): (HeapHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "HeapCompact";
    if flags.0 & !COMPACT_FLAGS != 0 {
        return Err(unsupported(API, Kernel32Case::OtherHeapFlags));
    }
    let which = check(ctx, API, heap.0, 0)?;
    if let Some(reply) = serialized(ctx, heap.0, flags.0)? {
        return Ok(reply);
    }
    let heaps = &ctx.dll().heaps;
    let longest = match which {
        Which::Process => heaps.process.longest_free(0),
        Which::Made(handle) => {
            let made = heaps.made.get(&handle).ok_or(crate::win::state("作ったヒープでない"))?;
            made.heap.longest_free(made.reserved.end.saturating_sub(made.reserved.committed))
        }
    };
    if longest == 0 { Err(unsupported(API, Kernel32Case::HeapWithoutFreeSpace)) } else { Ok(Reply::Return(longest)) }
}

impl crate::win::Windows {
    /// プロセスのヒープの使っているブロック `start` を、呼び出しの文脈なしに解放する (スレッドの終わりの後始末)。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
    /// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self
    pub fn free_process_block(&mut self, start: u32) -> bool {
        self.own.kernel32.heaps.process.free(start)
    }
}

#[cfg(kani)]
mod proofs;
