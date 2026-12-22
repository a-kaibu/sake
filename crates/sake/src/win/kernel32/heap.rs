//! ヒープ (kernel32 の `GetProcessHeap`・`HeapAlloc`・`HeapReAlloc`・`HeapSize`・`HeapFree`・`HeapCreate`・
//! `HeapDestroy`・`HeapSetInformation`・`HeapCompact`・`HeapValidate`)。
//!
//! ブロックの覚えはホストに置き、ゲストのメモリには中身だけを置く。領域は 1 MiB ずつ (それより
//! 大きい要求はその大きさで) 取り、ブロックは 8 バイトの境に揃える (Windows 実機の 32 ビットの
//! ヒープと同じ揃え。guest/heap.golden)。FreeType の Windows の ftsystem.c は、プロセスのヒープに
//! 確保・伸縮・解放を頼む。
//!
//! ブロックごとに、ゲストが頼んだ大きさ ([`Requested`]、`HeapSize` が返す数) と、内部で 8 の倍数に
//! 揃えた確保容量 ([`Capacity`]) を別の型で覚える。HEAP_ZERO_MEMORY の伸長が 0 にする範囲は
//! 頼んだ大きさで決まり、容量が変わらない伸長でも `[前の大きさ, 新しい大きさ)` を 0 にする。
//!
//! `HeapCreate` のヒープは、64 KiB の境の区画の先頭をハンドルにし (guest/heapcreate.golden の create.low)、
//! 先頭のページはヒープの見出しとしてブロックに使わない。区画は予約し、確定するのは初めの大きさ (ページに
//! 切り上げ、少なくとも 1 ページ) だけ。区画の長さは、伸びるヒープ (最大の大きさが 0) なら初めの大きさを
//! 64 KiB に切り上げて 64 KiB 足した長さ、伸びないヒープなら最大の大きさ (と初めの大きさの大きい方)。空いた
//! 範囲が足りなければ、確定した範囲の後ろに「容量 + 8 バイト」をページに切り上げた分を確定して足す
//! (Windows 実機の区画の確定と予約の長さ: guest/heapcommit.golden)。予約の残りでも足りなければ、伸びるヒープは
//! プロセスのヒープと同じく領域を足し、伸びないヒープは NULL と ERROR_NOT_ENOUGH_MEMORY (fixed.over)。
//! `HeapDestroy` は全ての領域を返す。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use std::collections::{BTreeMap, BTreeSet};

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::{PAGE, PageLen, Va, align_up, host_len};
use crate::win::ctx::{Ctx, FromArg};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// ヒープの関数。
pub static APIS: [Api; 10] = [
    api!(Kernel32, "HeapSetInformation", heap_set_information),
    api!(Kernel32, "GetProcessHeap", get_process_heap),
    api!(Kernel32, "HeapAlloc", heap_alloc),
    api!(Kernel32, "HeapReAlloc", heap_re_alloc),
    api!(Kernel32, "HeapSize", heap_size),
    api!(Kernel32, "HeapFree", heap_free),
    api!(Kernel32, "HeapCreate", heap_create),
    api!(Kernel32, "HeapDestroy", heap_destroy),
    api!(Kernel32, "HeapCompact", heap_compact),
    api!(Kernel32, "HeapValidate", heap_validate),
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
/// ブロックの揃え。
const ALIGN: u32 = 8;
/// 一度に取る領域の大きさ。
const CHUNK: u32 = 1024 * 1024;
/// HeapCreate のヒープの見出し (区画の先頭のページ、ブロックに使わない)。
const HEADER: u32 = PAGE;
/// 伸びるヒープの初めの区画で、初めの大きさ (64 KiB に切り上げ) の後ろに予約する長さ。
const GROWABLE_RESERVE: u32 = 0x1_0000;
/// 伸びるヒープの初めの区画の確保の粒度。
const GRANULE: u32 = 0x1_0000;

/// ゲストが頼んだブロックの大きさ (バイト)。`HeapSize` が返し、HEAP_ZERO_MEMORY の伸長が 0 にする範囲を決める。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Requested(u32);

/// ブロックの確保容量 (8 の倍数、1 以上)。値は [`Capacity::of`] からだけ作る。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Capacity(u32);

impl Capacity {
    /// 頼まれた大きさを入れる最も小さい容量 (0 バイトの要求も 8)。32 ビットを超えれば `None`。
    ///
    /// # 契約
    /// - 拒む: 揃えると 32 ビットを超えれば `None`
    /// - 後: `size` 以上の最も小さい 8 の倍数 (0 なら 8) @test(the_heap_scenario_translated_matches_windows) @kani(heap_block_rules)
    fn of(size: Requested) -> Option<Capacity> {
        align_up(size.0.max(1), ALIGN).map(Capacity)
    }

    /// 容量のバイト数。
    ///
    /// # 契約
    /// - 後: 8 の倍数のバイト数
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn get(self) -> u32 {
        self.0
    }
}

/// 使っているブロックの覚え。
#[derive(Debug, Clone, Copy)]
struct Block {
    /// ゲストが最後に頼んだ大きさ。
    size: Requested,
    /// 確保容量 (`size` 以上)。
    capacity: Capacity,
}

/// 一つのヒープの覚え: 空いた範囲 (先頭から長さへ) と使っているブロック (先頭からブロックへ)、足した領域の先頭。
#[derive(Debug, Default)]
struct Heap {
    free: BTreeMap<u32, u32>,
    used: BTreeMap<u32, Block>,
    regions: BTreeSet<u32>,
}

/// `HeapCreate` で作ったヒープの初めの区画の、確定した範囲の終わりと予約の終わり。
#[derive(Debug, Clone, Copy)]
struct Reserved {
    /// 確定した範囲の終わり (ページの境)。
    committed: u32,
    /// 区画の終わり。
    end: u32,
}

/// `HeapCreate` で作ったヒープの一つ。
#[derive(Debug)]
struct Made {
    /// ブロックの覚え。
    heap: Heap,
    /// 確保した領域の先頭 (初めの区画が先頭、ハンドル)。
    regions: Vec<u32>,
    /// 伸びるか (最大の大きさが 0)。
    growable: bool,
    /// HEAP_GENERATE_EXCEPTIONS で作ったか (確保の失敗を NULL でなく例外で知らせる)。
    raises: bool,
    /// 初めの区画の確定と予約。
    reserved: Reserved,
}

/// プロセスのヒープと、`HeapCreate` で作ったヒープ (ハンドル、初めの区画の先頭からヒープへ)。
#[derive(Debug, Default)]
pub(in crate::win) struct Heaps {
    process: Heap,
    made: BTreeMap<u32, Made>,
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

impl Heap {
    /// 新しく確保した領域を空いた範囲に入れる。前後に別の領域が隣り合っていても、範囲はつながない: ブロックは一つの領域の
    /// 中に収まる。
    ///
    /// # 契約
    /// - 前: `[start, start + len)` は新しく確保した領域の全体
    /// - 後: 領域の先頭を覚え、その範囲を一つの空いた範囲に入れる @test(sake::guests vwalk::the_default_host_matches_windows)
    /// - 変える: self.free, self.regions
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, u32))]
    fn add_region(&mut self, start: u32, len: u32) {
        self.regions.insert(start);
        self.release(start, len);
    }

    /// 空いた範囲を入れ、同じ領域の中の前後の空いた範囲とつなぐ。
    ///
    /// # 契約
    /// - 前: `[start, start + len)` は使っているブロックとも空いた範囲とも重ならない
    /// - 後: その範囲を空いた範囲に入れ、同じ領域の中で隣り合う空いた範囲を一つにする @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, u32))]
    fn release(&mut self, start: u32, len: u32) {
        let (mut start, mut len) = (start, len);
        if !self.regions.contains(&start)
            && let Some((&before, &size)) = self.free.range(..start).next_back()
            && before.saturating_add(size) == start
        {
            self.free.remove(&before);
            start = before;
            len = len.saturating_add(size);
        }
        let next = start.saturating_add(len);
        if !self.regions.contains(&next)
            && let Some(size) = self.free.remove(&next)
        {
            len = len.saturating_add(size);
        }
        self.free.insert(start, len);
    }

    /// `block.capacity` バイトの空いた範囲を先頭から探して取る。無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 足りる空いた範囲が無ければ `None` で何も変えない
    /// - 後: 最も低い足りる範囲の先頭から容量のバイトを使っているブロック `block` にし、その先頭を返す @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, Block) -> Option<u32>)]
    fn take(&mut self, block: Block) -> Option<u32> {
        let len = block.capacity.get();
        let (&start, &size) = self.free.iter().find(|(_, size)| **size >= len)?;
        self.free.remove(&start);
        if size > len {
            self.free.insert(start.saturating_add(len), size.saturating_sub(len));
        }
        self.used.insert(start, block);
        Some(start)
    }

    /// 使っているブロックを空いた範囲に戻す。
    ///
    /// # 契約
    /// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
    /// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32) -> bool)]
    fn free(&mut self, start: u32) -> bool {
        let Some(found) = self.used.remove(&start) else { return false };
        self.release(start, found.capacity.get());
        true
    }

    /// ブロックのすぐ後ろの空いた範囲を使って、容量 `have` のブロックを `block` へその場で伸ばす。
    ///
    /// # 契約
    /// - 前: `start` は容量 `have` の使っているブロック、`block.capacity` は `have` より大きい
    /// - 拒む: 同じ領域のすぐ後ろに足りる空いた範囲が無ければ `false` で何も変えない
    /// - 後: ブロックを `block` にし、残りを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, Capacity, Block) -> bool)]
    fn grow_in_place(&mut self, start: u32, have: Capacity, block: Block) -> bool {
        let next = start.saturating_add(have.get());
        if self.regions.contains(&next) {
            return false;
        }
        let Some(&size) = self.free.get(&next) else { return false };
        let need = block.capacity.get().saturating_sub(have.get());
        if size < need {
            return false;
        }
        self.free.remove(&next);
        if size > need {
            self.free.insert(next.saturating_add(need), size.saturating_sub(need));
        }
        self.used.insert(start, block);
        true
    }

    /// 容量 `have` のブロックを、容量の小さいか同じ `block` へその場で縮め、余りを空いた範囲に戻す。
    ///
    /// # 契約
    /// - 前: `start` は容量 `have` の使っているブロック、`block.capacity` は `have` 以下
    /// - 後: ブロックを `block` にし、`[start + 新しい容量, start + have)` を空いた範囲に戻す @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, Capacity, Block))]
    fn shrink_in_place(&mut self, start: u32, have: Capacity, block: Block) {
        self.used.insert(start, block);
        if block.capacity < have {
            self.release(start.saturating_add(block.capacity.get()), have.get().saturating_sub(block.capacity.get()));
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
    let Some(chunk) = PageLen::covering(block.capacity.get().max(CHUNK)) else { return Ok(None) };
    let Ok(base) = needs::allocate(ctx, chunk, crate::win::kernel32::vm::Origin::Heap)? else { return Ok(None) };
    if let Which::Made(handle) = which
        && let Some(made) = ctx.dll_mut().heaps.made.get_mut(&handle)
    {
        made.regions.push(base.get());
    }
    let (heap, _) = ctx.dll_mut().heaps.get(which)?;
    heap.add_region(base.get(), chunk.get());
    Ok(heap.take(block))
}

/// 作ったヒープ `handle` の初めの区画で、確定した範囲の後ろに「容量 + 8 バイト」をページに切り上げた分を確定して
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
    let Some(len) = block.capacity.get().checked_add(ALIGN).and_then(|need| align_up(need, PAGE)) else { return Ok(None) };
    if reserved.end.saturating_sub(reserved.committed) < len {
        return Ok(None);
    }
    if needs::commit_reserved(ctx, reserved.committed, len)?.is_err() {
        return Ok(None);
    }
    let made = ctx.dll_mut().heaps.made.get_mut(&handle).ok_or(crate::win::state("作ったヒープでない"))?;
    made.reserved.committed = reserved.committed.saturating_add(len);
    made.heap.release(reserved.committed, len);
    Ok(made.heap.take(block))
}

/// ゲストのメモリの範囲を 0 にする。
///
/// # 契約
/// - 拒む: 書けなければ `End` (ヒープの領域は読み書きできるので内部の不変条件の違反)
/// - 後: `[start, start + len)` が 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
    let size = Requested(size);
    let Some(capacity) = Capacity::of(size) else { return Ok(None) };
    let Some(start) = allocate_in(ctx, which, Block { size, capacity })? else { return Ok(None) };
    if zeroed {
        zero(ctx, start, size.0)?;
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
pub(in crate::win) fn alloc_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    alloc_in(ctx, Which::Process, size, zeroed)
}

/// ヒープ `which` の使っているブロックの頼まれた大きさ。
///
/// # 契約
/// - 拒む: ヒープが無いか、使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, Which, u32) -> Option<u32>)]
fn size_in(ctx: &Ctx<'_, '_, Kernel32>, which: Which, start: u32) -> Option<u32> {
    let heap = match which {
        Which::Process => &ctx.dll().heaps.process,
        Which::Made(handle) => &ctx.dll().heaps.made.get(&handle)?.heap,
    };
    heap.used.get(&start).map(|block| block.size.0)
}

/// プロセスのヒープの使っているブロックの頼まれた大きさ ([`size_in`])。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(the_heap_scenario_translated_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, u32) -> Option<u32>)]
pub(in crate::win) fn size_of(ctx: &Ctx<'_, '_, Kernel32>, start: u32) -> Option<u32> {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> bool)]
pub(in crate::win) fn free_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: u32) -> bool {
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
pub(in crate::win) fn return_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: u32, what: &'static str) -> Result<(), End> {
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
    let (heap, _) = ctx.dll_mut().heaps.get(which)?;
    let old = *heap.used.get(&start).ok_or(crate::win::state("ヒープのブロックでない"))?;
    let size = Requested(size);
    let Some(capacity) = Capacity::of(size) else { return Ok(None) };
    let new = Block { size, capacity };
    let target = if capacity <= old.capacity {
        heap.shrink_in_place(start, old.capacity, new);
        start
    } else if heap.grow_in_place(start, old.capacity, new) {
        start
    } else if !may_move {
        return Ok(None);
    } else {
        let Some(moved) = allocate_in(ctx, which, new)? else { return Ok(None) };
        let mut bytes = vec![0u8; host_len(old.size.min(size).0)];
        abi::read_into(ctx.process(), ctx.env(), Va::new(start), &mut bytes)
            .and_then(|()| abi::write_bytes(ctx.process(), ctx.env(), Va::new(moved), &bytes))
            .or_fault()?
            .map_err(|_| crate::win::state("ヒープの領域を写せない"))?;
        ctx.dll_mut().heaps.get(which)?.0.free(start);
        moved
    };
    if zeroed && size > old.size {
        zero(ctx, target.saturating_add(old.size.0), size.0.saturating_sub(old.size.0))?;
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, bool, bool) -> Result<Option<u32>, End>)]
pub(in crate::win) fn resize_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, start: u32, size: u32, zeroed: bool, may_move: bool) -> Result<Option<u32>, End> {
    resize_in(ctx, Which::Process, start, size, zeroed, may_move)
}

/// ハンドルの指すヒープと、扱える旗か。
///
/// # 契約
/// - 拒む: プロセスのヒープでも作ったヒープでもない、HEAP_NO_SERIALIZE・HEAP_ZERO_MEMORY 以外の旗なら `End`
/// - 後: ハンドルの指すヒープ @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, u32, u32) -> Result<Which, End>)]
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
#[flux_rs::sig(fn(u32) -> bool)]
const fn accepted_flags(flags: u32) -> bool {
    flags & !(HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY) == 0
}

/// # 契約
/// - 拒む: なし
/// - 後: プロセスのヒープのハンドル (いつも同じ)
/// - 変える: なし
/// - 失敗: 何も変えない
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn heap_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, size): (u32, u32, u32)) -> Result<Reply, End> {
    let which = check(ctx, "HeapAlloc", heap, flags)?;
    if let Some(start) = alloc_in(ctx, which, size, flags & HEAP_ZERO_MEMORY != 0)? {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn heap_re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "HeapReAlloc";
    let which = check(ctx, API, heap, flags)?;
    if size_in(ctx, which, block).is_none() {
        return Err(unsupported(API, Kernel32Case::NotThisHeapBlock));
    }
    if let Some(target) = resize_in(ctx, which, block, size, flags & HEAP_ZERO_MEMORY != 0, true)? {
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn heap_size(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "HeapSize";
    let which = check(ctx, API, heap, flags)?;
    let size = size_in(ctx, which, block).ok_or(unsupported(API, Kernel32Case::NotThisHeapBlock))?;
    Ok(Reply::Return(size))
}

/// # 契約
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでないなら `End`
/// - 後: NULL なら何もせず TRUE。他はブロックを解放して TRUE @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn heap_free(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "HeapFree";
    let which = check(ctx, API, heap, flags)?;
    if block == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if size_in(ctx, which, block).is_none() {
        return Err(unsupported(API, Kernel32Case::NotThisHeapBlock));
    }
    free_in(ctx, which, block)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`check`] の拒むヒープと旗なら `End`
/// - 後: NULL (ヒープの全体) かヒープの使っているブロックの先頭なら TRUE、ブロックの途中・他のヒープのブロック・解放したブロックは FALSE。最後のエラーは変えない (guest/kernmisc.golden の heap.*) @test(sake::guests kernmisc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn heap_validate(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (u32, u32, u32)) -> Result<Reply, End> {
    let which = check(ctx, "HeapValidate", heap, flags)?;
    let sound = block == 0 || size_in(ctx, which, block).is_some();
    Ok(Reply::Return(if sound { TRUE } else { FALSE }))
}

/// 確保に失敗したヒープが HEAP_GENERATE_EXCEPTIONS で作ったものなら、その例外 (記録の中身を Windows で
/// 測っていない) を扱わない使い方として止める。
///
/// # 契約
/// - 拒む: HEAP_GENERATE_EXCEPTIONS で作ったヒープなら `Unsupported`
/// - 後: 他のヒープなら何もしない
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn heap_create(ctx: &mut Ctx<'_, '_, Kernel32>, (options, initial, maximum): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "HeapCreate";
    if options & !(HEAP_NO_SERIALIZE | HEAP_GENERATE_EXCEPTIONS) != 0 {
        return Err(unsupported(API, Kernel32Case::OtherHeapOption));
    }
    let growable = maximum == 0;
    let over = || unsupported(API, Kernel32Case::SizeOver32Bits);
    let commit = align_up(initial, PAGE).ok_or_else(over)?.max(HEADER);
    let len = if growable {
        align_up(initial, GRANULE).and_then(|granules| granules.checked_add(GROWABLE_RESERVE)).ok_or_else(over)?
    } else {
        align_up(initial.max(maximum), PAGE).ok_or_else(over)?
    };
    if !growable && len <= HEADER {
        return Err(unsupported(API, Kernel32Case::FixedHeapUnderOnePage));
    }
    let base = needs::reserve_committing(ctx, len, commit, crate::win::kernel32::vm::Origin::CreatedHeap)?.map_err(|_| unsupported(API, Kernel32Case::SlotsExhausted))?;
    let mut heap = Heap::default();
    if commit > HEADER {
        heap.release(base.get().saturating_add(HEADER), commit.saturating_sub(HEADER));
    }
    let reserved = Reserved { committed: base.get().saturating_add(commit), end: base.get().saturating_add(len) };
    ctx.dll_mut().heaps.made.insert(base.get(), Made { heap, regions: vec![base.get()], growable, raises: options & HEAP_GENERATE_EXCEPTIONS != 0, reserved });
    Ok(Reply::Return(base.get()))
}

/// # 契約
/// - 拒む: 作ったヒープでない (プロセスのヒープを含む) なら `End`
/// - 後: ヒープの全ての領域を返して覚えを消し、TRUE を返す (最後のエラーは変えない) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を返す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn heap_destroy(ctx: &mut Ctx<'_, '_, Kernel32>, (heap,): (u32,)) -> Result<Reply, End> {
    let made = ctx.dll_mut().heaps.made.remove(&heap).ok_or(unsupported("HeapDestroy", Kernel32Case::NotCreatedHeap))?;
    for region in made.regions {
        needs::release(ctx, Va::new(region))?;
    }
    Ok(Reply::Return(TRUE))
}

/// ヒープ `free` の一番長い空いた範囲と、予約の残り `rest` の長い方。
///
/// # 契約
/// - 後: 空いた範囲と `rest` の最大 (どちらも無ければ 0) @kani(heap_largest_free) @test(sake::guests heapcompact::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
#[flux_rs::spec(fn(F, u32) -> u32)]
fn largest<F: Iterator<Item = u32>>(free: F, rest: u32) -> u32 {
    free.fold(rest, u32::max)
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn heap_compact(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "HeapCompact";
    if flags & !COMPACT_FLAGS != 0 {
        return Err(unsupported(API, Kernel32Case::OtherHeapFlags));
    }
    let heaps = &ctx.dll().heaps;
    let longest = match check(ctx, API, heap, 0)? {
        Which::Process => largest(heaps.process.free.values().copied(), 0),
        Which::Made(handle) => {
            let made = heaps.made.get(&handle).ok_or(crate::win::state("作ったヒープでない"))?;
            largest(made.heap.free.values().copied(), made.reserved.end.saturating_sub(made.reserved.committed))
        }
    };
    if longest == 0 { Err(unsupported(API, Kernel32Case::HeapWithoutFreeSpace)) } else { Ok(Reply::Return(longest)) }
}

/// HeapSetInformation の情報の種類 (HEAP_INFORMATION_CLASS)。
#[derive(Clone, Copy)]
enum HeapClass {
    /// HeapCompatibilityInformation (0)。
    Compatibility,
    /// HeapEnableTerminationOnCorruption (1)。
    Termination,
    /// HeapOptimizeResources (3)。
    Optimize,
    /// 他の番号。
    Other,
}

impl FromArg for HeapClass {
    /// 篩型で絞らない: 種類の番号はゲストの値で、u32 の全ての値をとる
    #[flux_rs::sig(fn(u32) -> HeapClass)]
    fn from_arg(raw: u32) -> Self {
        match raw {
            0 => HeapClass::Compatibility,
            1 => HeapClass::Termination,
            3 => HeapClass::Optimize,
            _ => HeapClass::Other,
        }
    }
}

/// ゲストが渡した情報の置き場のバイト数。
#[derive(Clone, Copy)]
struct InfoLength(u32);

impl FromArg for InfoLength {
    /// 篩型で絞らない: 長さはゲストの値で、u32 の全ての値をとる
    #[flux_rs::sig(fn(u32) -> InfoLength)]
    fn from_arg(raw: u32) -> Self {
        InfoLength(raw)
    }
}
/// 低断片化ヒープ (HeapCompatibilityInformation の値で受け付ける唯一のもの)。
const LOW_FRAGMENTATION: u32 = 2;

/// ヒープの情報を置く。Windows 実機で測った答え (guest/sysmisc.golden の heap.*):
/// HeapCompatibilityInformation は長さが 4 未満なら ERROR_INSUFFICIENT_BUFFER、値が 2 (低断片化) なら TRUE、
/// 他の値は ERROR_GEN_FAILURE。値の置き場が読めなければアクセス違反の例外。HeapEnableTerminationOnCorruption は
/// ヒープと値に関わらず TRUE。HeapOptimizeResources は値の置き場が NULL なら (ヒープに関わらず) ERROR_INVALID_PARAMETER。
/// 他の種類は TRUE。sake のヒープは低断片化の切り替えで確保の答えを変えない。
///
/// # 契約
/// - 拒む: HeapEnableTerminationOnCorruption・HeapOptimizeResources 以外で [`check`] の拒むヒープ、HeapOptimizeResources の NULL でない値の置き場 (Windows で測っていない) は `End`
/// - 後: 上の答え。成功は最後のエラーを変えない @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn heap_set_information(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, kind, info, InfoLength(length)): (Va, HeapClass, Va, InfoLength)) -> Result<Reply, End> {
    const API: &str = "HeapSetInformation";
    let after = match information_step(kind, info.get(), length) {
        Step::Done(answer) => return Ok(Reply::Return(answer)),
        Step::Fail(error) => return ctx.fail(error, FALSE),
        Step::Unmeasured => return Err(unsupported(API, Kernel32Case::HeapOptimizeWithInformation)),
        Step::Heap(after) => after,
    };
    check(ctx, API, heap.get(), 0)?;
    match after {
        AfterHeap::Done => Ok(Reply::Return(TRUE)),
        AfterHeap::TooShort => ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
        AfterHeap::ReadValue => {
            let value = match ctx.read_or_raise::<u32>(info)? {
                Ok(value) => value,
                Err(reply) => return Ok(reply),
            };
            match compatibility_answer(value) {
                None => Ok(Reply::Return(TRUE)),
                Some(error) => ctx.fail(error, FALSE),
            }
        }
    }
}

/// HeapSetInformation の最初の決め方 (ヒープを確かめる前)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// ヒープに関わらずこの BOOL を返す。
    Done(u32),
    /// ヒープに関わらずこのエラーで FALSE。
    Fail(WinError),
    /// Windows で測っていない使い方。
    Unmeasured,
    /// ヒープを確かめてから続ける。
    Heap(AfterHeap),
}

/// ヒープを確かめた後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterHeap {
    /// TRUE を返す。
    Done,
    /// 置き場が 4 バイトより短い (ERROR_INSUFFICIENT_BUFFER)。
    TooShort,
    /// 置き場の値を読んで [`compatibility_answer`] で決める。
    ReadValue,
}

/// 種類・値の置き場・長さからの最初の決め方 (上の測った答え)。
///
/// # 契約
/// - 後: HeapEnableTerminationOnCorruption は TRUE、HeapOptimizeResources は置き場が NULL なら INVALID_PARAMETER で他は測っていない、HeapCompatibilityInformation はヒープの後に長さ 4 未満なら短い・他は値を読む、他の種類はヒープの後に TRUE @kani(heap_set_information_steps)
///
/// 篩型で絞らない: 置き場の番地と長さはゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(HeapClass, u32, u32) -> Step)]
const fn information_step(kind: HeapClass, info: u32, length: u32) -> Step {
    match kind {
        HeapClass::Termination => Step::Done(TRUE),
        HeapClass::Optimize => if info == 0 { Step::Fail(WinError::INVALID_PARAMETER) } else { Step::Unmeasured },
        HeapClass::Compatibility => Step::Heap(if length < 4 { AfterHeap::TooShort } else { AfterHeap::ReadValue }),
        HeapClass::Other => Step::Heap(AfterHeap::Done),
    }
}

/// HeapCompatibilityInformation の値の答え。
///
/// # 契約
/// - 拒む: なし
/// - 後: 2 (低断片化) なら `None` (TRUE)、他は ERROR_GEN_FAILURE @kani(heap_set_information_steps)
///
/// 篩型で絞らない: 値はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> Option<WinError>)]
const fn compatibility_answer(value: u32) -> Option<WinError> {
    if value == LOW_FRAGMENTATION { None } else { Some(WinError::GEN_FAILURE) }
}

/// プロセスのヒープの使っているブロック `start` を、呼び出しの文脈なしに解放する (スレッドの終わりの後始末)。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
/// - 変える: kernel32
///
/// 篩型で絞らない: 番地はどの値でも (ブロックでなければ何もしない)
#[flux_rs::spec(fn(&mut Kernel32, u32) -> bool)]
pub(in crate::win) fn free_process_block(kernel32: &mut Kernel32, start: u32) -> bool {
    kernel32.heaps.process.free(start)
}

#[cfg(kani)]
mod proofs;

/// 試験のための、使っているブロック一つ (先頭 `start`、`size` バイト) だけのプロセスのヒープ。
#[cfg(test)]
pub(in crate::win) fn one_process_block(kernel32: &mut Kernel32, start: u32, size: u32) {
    let size = Requested(size);
    kernel32.heaps.process.used.insert(start, Block { size, capacity: Capacity::of(size).unwrap() });
}
