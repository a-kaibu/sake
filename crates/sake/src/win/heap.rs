//! ヒープ (kernel32 の `GetProcessHeap`・`HeapAlloc`・`HeapReAlloc`・`HeapSize`・`HeapFree`・`HeapCreate`・
//! `HeapDestroy`)。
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
//! 先頭のページはヒープの見出しとしてブロックに使わない。最大の大きさが 0 なら伸びるヒープで、足りなければ
//! プロセスのヒープと同じく領域を足す。最大の大きさを決めたヒープは初めの大きさと最大の大きい方の区画だけを
//! 使い、足りない確保は NULL と ERROR_NOT_ENOUGH_MEMORY (fixed.over)。`HeapDestroy` は全ての領域を返す。

use std::collections::BTreeMap;

use super::api::{Api, At, TRUE, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::{PAGE, Va, align_up, host_len};

/// ヒープの関数。
pub static APIS: [Api; 7] = [
    api!("kernel32", "GetProcessHeap", get_process_heap, 0),
    api!("kernel32", "HeapAlloc", heap_alloc, 3),
    api!("kernel32", "HeapReAlloc", heap_re_alloc, 4),
    api!("kernel32", "HeapSize", heap_size, 3),
    api!("kernel32", "HeapFree", heap_free, 3),
    api!("kernel32", "HeapCreate", heap_create, 3),
    api!("kernel32", "HeapDestroy", heap_destroy, 1),
];

/// プロセスのヒープのハンドル (Windows 実機と同じく、ゲストが値を比べる以外に使わない数)。
const PROCESS_HEAP: u32 = 0x0001_0000;
/// HEAP_NO_SERIALIZE・HEAP_ZERO_MEMORY。
const HEAP_NO_SERIALIZE: u32 = 0x0000_0001;
const HEAP_ZERO_MEMORY: u32 = 0x0000_0008;
/// ブロックの揃え。
const ALIGN: u32 = 8;
/// 一度に取る領域の大きさ。
const CHUNK: u32 = 1024 * 1024;
/// HeapCreate のヒープの見出し (区画の先頭のページ、ブロックに使わない)。
const HEADER: u32 = PAGE;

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
    /// - 前: なし
    /// - 拒む: 揃えると 32 ビットを超えれば `None`
    /// - 後: `size` 以上の最も小さい 8 の倍数 (0 なら 8) @test(the_heap_scenario_translated_matches_windows)
    fn of(size: Requested) -> Option<Capacity> {
        align_up(size.0.max(1), ALIGN).map(Capacity)
    }

    /// 容量のバイト数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 8 の倍数のバイト数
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

/// 一つのヒープの覚え: 空いた範囲 (先頭から長さへ) と使っているブロック (先頭からブロックへ)。
#[derive(Debug, Default)]
struct Heap {
    free: BTreeMap<u32, u32>,
    used: BTreeMap<u32, Block>,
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
}

/// プロセスのヒープと、`HeapCreate` で作ったヒープ (ハンドル、初めの区画の先頭からヒープへ)。
#[derive(Debug, Default)]
pub(super) struct Heaps {
    process: Heap,
    made: BTreeMap<u32, Made>,
}

impl Heaps {
    /// ヒープ `which` のブロックの覚えと、伸びるか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 作ったヒープの無いハンドルなら `End` (呼ぶ側が確かめてある内部の不変条件の違反)
    /// - 後: ヒープの覚えと伸びるか @test(the_heap_scenario_translated_matches_windows) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
    /// - 変える: self.process, self.made
    /// - 失敗: 何も変えない
    fn get(&mut self, which: Which) -> Result<(&mut Heap, bool), End> {
        match which {
            Which::Process => Ok((&mut self.process, true)),
            Which::Made(handle) => self.made.get_mut(&handle).map(|made| (&mut made.heap, made.growable)).ok_or(super::state("作ったヒープでない")),
        }
    }
}

impl Heap {
    /// 空いた範囲を入れ、前後の空いた範囲とつなぐ。
    ///
    /// # 契約
    /// - 前: `[start, start + len)` は使っているブロックとも空いた範囲とも重ならない
    /// - 後: その範囲を空いた範囲に入れ、隣り合う空いた範囲を一つにする @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free
    fn release(&mut self, start: u32, len: u32) {
        let (mut start, mut len) = (start, len);
        if let Some((&before, &size)) = self.free.range(..start).next_back()
            && before.saturating_add(size) == start
        {
            self.free.remove(&before);
            start = before;
            len = len.saturating_add(size);
        }
        if let Some(size) = self.free.remove(&start.saturating_add(len)) {
            len = len.saturating_add(size);
        }
        self.free.insert(start, len);
    }

    /// `block.capacity` バイトの空いた範囲を先頭から探して取る。無ければ `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 足りる空いた範囲が無ければ `None` で何も変えない
    /// - 後: 最も低い足りる範囲の先頭から容量のバイトを使っているブロック `block` にし、その先頭を返す @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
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
    /// - 前: なし
    /// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
    /// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
    fn free(&mut self, start: u32) -> bool {
        let Some(found) = self.used.remove(&start) else { return false };
        self.release(start, found.capacity.get());
        true
    }

    /// ブロックのすぐ後ろの空いた範囲を使って、容量 `have` のブロックを `block` へその場で伸ばす。
    ///
    /// # 契約
    /// - 前: `start` は容量 `have` の使っているブロック、`block.capacity` は `have` より大きい
    /// - 拒む: すぐ後ろに足りる空いた範囲が無ければ `false` で何も変えない
    /// - 後: ブロックを `block` にし、残りを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
    fn grow_in_place(&mut self, start: u32, have: Capacity, block: Block) -> bool {
        let next = start.saturating_add(have.get());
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
/// - 前: なし
/// - 拒む: 伸びないヒープで足りないか、領域を確保できなければ `None` (ヒープは前のまま)
/// - 後: 新しいブロックの先頭。足した領域は読み書きできる @test(the_heap_scenario_translated_matches_windows) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env, win.allocations — 場所を探して確保する途中で止まる
fn allocate_in(win: &mut Windows, env: &mut Env<'_>, which: Which, block: Block) -> Result<Option<u32>, End> {
    let (heap, growable) = win.heaps.get(which)?;
    if let Some(start) = heap.take(block) {
        return Ok(Some(start));
    }
    if !growable {
        return Ok(None);
    }
    let Some(chunk) = align_up(block.capacity.get().max(CHUNK), PAGE) else { return Ok(None) };
    let Ok(base) = win.allocate(env, chunk, super::vm::Origin::Heap)? else { return Ok(None) };
    if let Which::Made(handle) = which
        && let Some(made) = win.heaps.made.get_mut(&handle)
    {
        made.regions.push(base.get());
    }
    let (heap, _) = win.heaps.get(which)?;
    heap.release(base.get(), chunk);
    Ok(heap.take(block))
}

/// ゲストのメモリの範囲を 0 にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けなければ `End` (ヒープの領域は読み書きできるので内部の不変条件の違反)
/// - 後: `[start, start + len)` が 0
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn zero(win: &Windows, env: &mut Env<'_>, start: u32, len: u32) -> Result<(), End> {
    let bytes = vec![0u8; host_len(len)];
    env.mem(win.process, |mem| mem.write(Va::new(start), &bytes))?.map_err(|_| super::state("ヒープの領域へ書けない"))
}

/// ヒープ `which` から `size` バイトのブロックを取る (`zeroed` なら中身を 0 にする)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 作ったヒープの無いハンドルなら `End`。取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさ `size` のブロックの先頭 @test(the_heap_scenario_translated_matches_windows) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env, win.allocations — 領域を足す途中で止まる
fn alloc_in(win: &mut Windows, env: &mut Env<'_>, which: Which, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    let size = Requested(size);
    let Some(capacity) = Capacity::of(size) else { return Ok(None) };
    let Some(start) = allocate_in(win, env, which, Block { size, capacity })? else { return Ok(None) };
    if zeroed {
        zero(win, env, start, size.0)?;
    }
    Ok(Some(start))
}

/// プロセスのヒープから `size` バイトのブロックを取る ([`alloc_in`])。Global と Local のメモリが使う。
///
/// # 契約
/// - 前: なし
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさ `size` のブロックの先頭 @test(the_heap_scenario_translated_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env, win.allocations — 領域を足す途中で止まる
pub(super) fn alloc_bytes(win: &mut Windows, env: &mut Env<'_>, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    alloc_in(win, env, Which::Process, size, zeroed)
}

/// ヒープ `which` の使っているブロックの頼まれた大きさ。
///
/// # 契約
/// - 前: なし
/// - 拒む: ヒープが無いか、使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(the_heap_scenario_translated_matches_windows) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
fn size_in(win: &Windows, which: Which, start: u32) -> Option<u32> {
    let heap = match which {
        Which::Process => &win.heaps.process,
        Which::Made(handle) => &win.heaps.made.get(&handle)?.heap,
    };
    heap.used.get(&start).map(|block| block.size.0)
}

/// プロセスのヒープの使っているブロックの頼まれた大きさ ([`size_in`])。
///
/// # 契約
/// - 前: なし
/// - 拒む: 使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(the_heap_scenario_translated_matches_windows)
pub(super) fn size_of(win: &Windows, start: u32) -> Option<u32> {
    size_in(win, Which::Process, start)
}

/// ヒープ `which` の使っているブロックを解放する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 作ったヒープの無いハンドルなら `End`。使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: win.heaps
/// - 失敗: 何も変えない
fn free_in(win: &mut Windows, which: Which, start: u32) -> Result<bool, End> {
    let (heap, _) = win.heaps.get(which)?;
    Ok(heap.free(start))
}

/// プロセスのヒープの使っているブロックを解放する ([`free_in`])。
///
/// # 契約
/// - 前: なし
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
/// - 変える: win.heaps
pub(super) fn free_bytes(win: &mut Windows, start: u32) -> bool {
    win.heaps.process.free(start)
}

/// ヒープ `which` の使っているブロックを `size` バイトに伸縮する。容量が足りるか後ろが空いていればその場で、他は
/// `may_move` なら同じヒープの新しいブロックへ前の中身 (前に頼まれた大きさと `size` の小さい方) を写して前を
/// 解放する。`zeroed` なら `[前に頼まれた大きさ, size)` を 0 にする。
///
/// # 契約
/// - 前: `start` はそのヒープの使っているブロックの先頭 @caller
/// - 拒む: 使っているブロックでなければ `End`。その場で伸ばせず動かせない (`may_move` でない) か、
///   確保できなければ `None` (前のブロックは残る)
/// - 後: 伸縮したブロックの先頭 @test(the_heap_scenario_translated_matches_windows) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env, win.heaps, win.allocations — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
fn resize_in(win: &mut Windows, env: &mut Env<'_>, which: Which, start: u32, size: u32, zeroed: bool, may_move: bool) -> Result<Option<u32>, End> {
    let (heap, _) = win.heaps.get(which)?;
    let old = *heap.used.get(&start).ok_or(super::state("ヒープのブロックでない"))?;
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
        let Some(moved) = allocate_in(win, env, which, new)? else { return Ok(None) };
        let mut bytes = vec![0u8; host_len(old.size.min(size).0)];
        env.mem(win.process, |mem| {
            mem.read(Va::new(start), &mut bytes)?;
            mem.write(Va::new(moved), &bytes)
        })?
        .map_err(|_| super::state("ヒープの領域を写せない"))?;
        win.heaps.get(which)?.0.free(start);
        moved
    };
    if zeroed && size > old.size {
        zero(win, env, target.saturating_add(old.size.0), size.0.saturating_sub(old.size.0))?;
    }
    Ok(Some(target))
}

/// プロセスのヒープの使っているブロックを伸縮する ([`resize_in`])。Global と Local のメモリが使う。
///
/// # 契約
/// - 前: `start` はプロセスのヒープの使っているブロックの先頭 @caller
/// - 拒む: 使っているブロックでなければ `End`。その場で伸ばせず動かせないか、確保できなければ `None` (前のブロックは残る)
/// - 後: 伸縮したブロックの先頭 @test(the_heap_scenario_translated_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env, win.heaps, win.allocations — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
pub(super) fn resize_bytes(win: &mut Windows, env: &mut Env<'_>, start: u32, size: u32, zeroed: bool, may_move: bool) -> Result<Option<u32>, End> {
    resize_in(win, env, Which::Process, start, size, zeroed, may_move)
}

/// ハンドルの指すヒープと、扱える旗か。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めるがプロセスのヒープでも作ったヒープでもないハンドルなら `End`
/// - 後: ハンドルの指すヒープ。読めないハンドルは access violation の答え @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために書き換えられる形で借りる。ゲストの状態は変えない
fn check(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, heap: u32, _flags: u32) -> Result<Result<Which, Reply>, End> {
    // 実機は他の旗 (HEAP_GENERATE_EXCEPTIONS など) も受け付けて確保する (membad プローブの heapflags.other)。
    // 例外を起こす流儀の違いは失敗の経路にだけ出る — 測っていないので受け付けておく。
    if heap == PROCESS_HEAP {
        return Ok(Ok(Which::Process));
    }
    if win.heaps.made.contains_key(&heap) {
        return Ok(Ok(Which::Made(heap)));
    }
    // 実機はヒープを検証しない — 見出しの欄を指し子として辿るので、ヒープでないメモリは辿った先で
    // access violation となる (membad プローブの heapalloc.wild/zero/readable/exe — zeros では先が 0 で潰れる)。
    // 最初に読むのは +8 の欄 (wild は +8・zero は 8 で落ちる — membad プローブで測定)。
    // 再現は深さ 1 の連鎖: 欄を読み、その値の先を読む。両方読める中身は仕組まれた縁で Unsupported に残す。
    let field = match env.mem(win.process, |mem| mem.read_u32(Va::new(heap.wrapping_add(8))))? {
        Ok(field) => field,
        Err(fault) => return Ok(Err(Reply::Raise(crate::win::access_violation(at.eip, fault)))),
    };
    // 辿る先は +4 の欄 (heapalloc.readable — zeros の先は 0 で、4 で落ちる)。
    match env.mem(win.process, |mem| mem.read_u32(Va::new(field.wrapping_add(4))))? {
        Ok(_) => Err(unsupported(api, "読めるがプロセスのヒープでも作ったヒープでもないハンドル")),
        Err(fault) => Ok(Err(Reply::Raise(crate::win::access_violation(at.eip, fault)))),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: プロセスのヒープのハンドル (いつも同じ)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_process_heap(_: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(PROCESS_HEAP))
}

/// # 契約
/// - 前: なし
/// - 拒む: [`check`] の拒むヒープと旗なら `End`
/// - 後: 8 バイトの境の、少なくとも `size` バイトのブロックを返す (HEAP_ZERO_MEMORY なら中身は 0)。確保できなければ (伸びないヒープで足りなければ) ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env, win.allocations — 領域を足す途中で止まる
fn heap_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [heap, flags, size]: [u32; 3]) -> Result<Reply, End> {
    let which = match check(win, env, at, "HeapAlloc", heap, flags)? {
        Ok(which) => which,
        Err(reply) => return Ok(reply),
    };
    match alloc_in(win, env, which, size, flags & HEAP_ZERO_MEMORY != 0)? {
        Some(start) => Ok(Reply::Return(start)),
        None => win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでない (NULL を含む) なら `End`
/// - 後: ブロックを `size` バイトに伸縮して先頭を返す。容量が足りるか後ろが空いていればその場で、他は同じヒープの新しいブロックへ前の中身 (前に頼まれた大きさと `size` の小さい方) を写して前を解放する。頼まれた大きさは縮めても覚え、HEAP_ZERO_MEMORY なら `[前に頼まれた大きさ, size)` を 0 にする (容量が変わらなくても)。確保できなければ ERROR_NOT_ENOUGH_MEMORY で NULL (前のブロックは残る) @test(the_heap_scenario_translated_matches_windows) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env, win.heaps, win.allocations — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
fn heap_re_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [heap, flags, block, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "HeapReAlloc";
    let which = match check(win, env, at, API, heap, flags)? {
        Ok(which) => which,
        Err(reply) => return Ok(reply),
    };
    if size_in(win, which, block).is_none() {
        return Err(unsupported(API, "このヒープのブロックでない"));
    }
    match resize_in(win, env, which, block, size, flags & HEAP_ZERO_MEMORY != 0, true)? {
        Some(target) => Ok(Reply::Return(target)),
        None => win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでない (NULL を含む) なら `End`
/// - 後: ブロックに最後に頼まれた大きさ (容量ではない) を返す @test(the_heap_scenario_translated_matches_windows) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — ヒープの読み出しのために書き換えられる形で借りる。ゲストの状態は変えない
fn heap_size(win: &mut Windows, env: &mut Env<'_>, at: At, [heap, flags, block]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "HeapSize";
    let which = match check(win, env, at, API, heap, flags)? {
        Ok(which) => which,
        Err(reply) => return Ok(reply),
    };
    let size = size_in(win, which, block).ok_or(unsupported(API, "このヒープのブロックでない"))?;
    Ok(Reply::Return(size))
}

/// # 契約
/// - 前: なし
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでないなら `End`
/// - 後: NULL なら何もせず TRUE。他はブロックを解放して TRUE @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env, win.heaps
/// - 失敗: 変えうる env, win.heaps — ブロックを解放した後で止まることはない (読み出しは解放より先)
fn heap_free(win: &mut Windows, env: &mut Env<'_>, at: At, [heap, flags, block]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "HeapFree";
    let which = match check(win, env, at, API, heap, flags)? {
        Ok(which) => which,
        Err(reply) => return Ok(reply),
    };
    if block == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if size_in(win, which, block).is_none() {
        return Err(unsupported(API, "このヒープのブロックでない"));
    }
    free_in(win, which, block)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: HEAP_NO_SERIALIZE 以外の選択、1 ページ以下の伸びないヒープ、区画を取れなければ `End`
/// - 後: 64 KiB の境の区画を取り、その先頭をハンドルにして返す (最後のエラーは変えない)。先頭のページはブロックに使わない。最大の大きさが 0 なら初めの大きさと 1 MiB の大きい方の区画で伸びるヒープ、他は初めの大きさと最大の大きい方の区画だけの伸びないヒープ @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env — 区画を確定する途中で止まる
fn heap_create(win: &mut Windows, env: &mut Env<'_>, _: At, [options, initial, maximum]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "HeapCreate";
    if options & !HEAP_NO_SERIALIZE != 0 {
        return Err(unsupported(API, "HEAP_NO_SERIALIZE 以外の選択"));
    }
    let growable = maximum == 0;
    let want = if growable { initial.max(CHUNK) } else { initial.max(maximum) };
    let len = align_up(want, PAGE).ok_or(unsupported(API, "32 ビットを超える大きさ"))?;
    if len <= HEADER {
        return Err(unsupported(API, "1 ページ以下の伸びないヒープ"));
    }
    let base = win.allocate(env, len, super::vm::Origin::Heap)?.map_err(|_| unsupported(API, "区画を取れない"))?;
    let mut heap = Heap::default();
    heap.release(base.get().saturating_add(HEADER), len.saturating_sub(HEADER));
    win.heaps.made.insert(base.get(), Made { heap, regions: vec![base.get()], growable });
    Ok(Reply::Return(base.get()))
}

/// # 契約
/// - 前: なし
/// - 拒む: 作ったヒープでない (プロセスのヒープを含む) なら `End`
/// - 後: ヒープの全ての領域を返して覚えを消し、TRUE を返す (最後のエラーは変えない) @test(sake::heapcreate heapcreate::the_default_host_matches_windows)
/// - 変える: env, win.heaps, win.allocations
/// - 失敗: 変えうる env, win.heaps, win.allocations — 領域を返す途中で止まる
fn heap_destroy(win: &mut Windows, env: &mut Env<'_>, _: At, [heap]: [u32; 1]) -> Result<Reply, End> {
    let made = win.heaps.made.remove(&heap).ok_or(unsupported("HeapDestroy", "作ったヒープでない"))?;
    for region in made.regions {
        win.release(env, Va::new(region))?;
    }
    Ok(Reply::Return(TRUE))
}
