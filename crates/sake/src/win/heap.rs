//! プロセスのヒープ (kernel32 の `GetProcessHeap`・`HeapAlloc`・`HeapReAlloc`・`HeapSize`・`HeapFree`)。
//!
//! ブロックの覚えはホストに置き、ゲストのメモリには中身だけを置く。領域は 1 MiB ずつ (それより
//! 大きい要求はその大きさで) 取り、ブロックは 8 バイトの境に揃える (Windows 実機の 32 ビットの
//! ヒープと同じ揃え。guest/heap.golden)。FreeType の Windows の ftsystem.c は、プロセスのヒープに
//! 確保・伸縮・解放を頼む。
//!
//! ブロックごとに、ゲストが頼んだ大きさ ([`Requested`]、`HeapSize` が返す数) と、内部で 8 の倍数に
//! 揃えた確保容量 ([`Capacity`]) を別の型で覚える。HEAP_ZERO_MEMORY の伸長が 0 にする範囲は
//! 頼んだ大きさで決まり、容量が変わらない伸長でも `[前の大きさ, 新しい大きさ)` を 0 にする。

use std::collections::BTreeMap;


use super::api::{Api, At, TRUE, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::{PAGE, Va, align_up, host_len};

/// ヒープの関数。
pub static APIS: [Api; 5] = [
    api!("kernel32", "GetProcessHeap", get_process_heap, 0),
    api!("kernel32", "HeapAlloc", heap_alloc, 3),
    api!("kernel32", "HeapReAlloc", heap_re_alloc, 4),
    api!("kernel32", "HeapSize", heap_size, 3),
    api!("kernel32", "HeapFree", heap_free, 3),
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

/// プロセスのヒープの覚え: 空いた範囲 (先頭から長さへ) と使っているブロック (先頭からブロックへ)。
#[derive(Debug, Default)]
pub(super) struct Heap {
    free: BTreeMap<u32, u32>,
    used: BTreeMap<u32, Block>,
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

/// ブロック `block` を取る。空いた範囲が足りなければ領域を足す。取れなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 領域を確保できなければ `None` (ヒープは前のまま)
/// - 後: 新しいブロックの先頭。足した領域は読み書きできる
/// - 変える: env, win.heap, win.allocations
/// - 失敗: 変えうる env, win.allocations — 場所を探して確保する途中で止まる
fn allocate(win: &mut Windows, env: &mut Env<'_>, block: Block) -> Result<Option<u32>, End> {
    if let Some(start) = win.heap.take(block) {
        return Ok(Some(start));
    }
    let Some(chunk) = align_up(block.capacity.get().max(CHUNK), PAGE) else { return Ok(None) };
    let Ok(base) = win.allocate(env, chunk, super::vm::Origin::Heap)? else { return Ok(None) };
    win.heap.release(base.get(), chunk);
    Ok(win.heap.take(block))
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

/// `size` バイトのブロックを取る (`zeroed` なら中身を 0 にする)。Global と Local のメモリも使う。
///
/// # 契約
/// - 前: なし
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさ `size` のブロックの先頭 @test(the_heap_scenario_translated_matches_windows)
/// - 変える: env, win.heap, win.allocations
/// - 失敗: 変えうる env, win.allocations — 領域を足す途中で止まる
pub(super) fn alloc_bytes(win: &mut Windows, env: &mut Env<'_>, size: u32, zeroed: bool) -> Result<Option<u32>, End> {
    let size = Requested(size);
    let Some(capacity) = Capacity::of(size) else { return Ok(None) };
    let Some(start) = allocate(win, env, Block { size, capacity })? else { return Ok(None) };
    if zeroed {
        zero(win, env, start, size.0)?;
    }
    Ok(Some(start))
}

/// 使っているブロックの頼まれた大きさ。
///
/// # 契約
/// - 前: なし
/// - 拒む: 使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(the_heap_scenario_translated_matches_windows)
pub(super) fn size_of(win: &Windows, start: u32) -> Option<u32> {
    win.heap.used.get(&start).map(|block| block.size.0)
}

/// 使っているブロックを解放する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
/// - 変える: win.heap
pub(super) fn free_bytes(win: &mut Windows, start: u32) -> bool {
    let Some(found) = win.heap.used.remove(&start) else { return false };
    win.heap.release(start, found.capacity.get());
    true
}

/// 使っているブロックを `size` バイトに伸縮する。容量が足りるか後ろが空いていればその場で、他は
/// `may_move` なら新しいブロックへ前の中身 (前に頼まれた大きさと `size` の小さい方) を写して前を
/// 解放する。`zeroed` なら `[前に頼まれた大きさ, size)` を 0 にする。
///
/// # 契約
/// - 前: `start` は使っているブロックの先頭 @caller
/// - 拒む: 使っているブロックでなければ `End`。その場で伸ばせず動かせない (`may_move` でない) か、
///   確保できなければ `None` (前のブロックは残る)
/// - 後: 伸縮したブロックの先頭 @test(the_heap_scenario_translated_matches_windows)
/// - 変える: env, win.heap, win.allocations
/// - 失敗: 変えうる env, win.heap, win.allocations — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
pub(super) fn resize_bytes(win: &mut Windows, env: &mut Env<'_>, start: u32, size: u32, zeroed: bool, may_move: bool) -> Result<Option<u32>, End> {
    let old = *win.heap.used.get(&start).ok_or(super::state("ヒープのブロックでない"))?;
    let size = Requested(size);
    let Some(capacity) = Capacity::of(size) else { return Ok(None) };
    let new = Block { size, capacity };
    let target = if capacity <= old.capacity {
        win.heap.shrink_in_place(start, old.capacity, new);
        start
    } else if win.heap.grow_in_place(start, old.capacity, new) {
        start
    } else if !may_move {
        return Ok(None);
    } else {
        let Some(moved) = allocate(win, env, new)? else { return Ok(None) };
        let mut bytes = vec![0u8; host_len(old.size.min(size).0)];
        env.mem(win.process, |mem| {
            mem.read(Va::new(start), &mut bytes)?;
            mem.write(Va::new(moved), &bytes)
        })?
        .map_err(|_| super::state("ヒープの領域を写せない"))?;
        win.heap.used.remove(&start);
        win.heap.release(start, old.capacity.get());
        moved
    };
    if zeroed && size > old.size {
        zero(win, env, target.saturating_add(old.size.0), size.0.saturating_sub(old.size.0))?;
    }
    Ok(Some(target))
}

/// プロセスのヒープと、扱える旗か。
///
/// # 契約
/// - 前: なし
/// - 拒む: プロセスのヒープでない、HEAP_NO_SERIALIZE・HEAP_ZERO_MEMORY 以外の旗なら `End`
/// - 後: 扱える
/// - 失敗: 何も変えない
fn check(api: &'static str, heap: u32, flags: u32) -> Result<(), End> {
    if heap != PROCESS_HEAP {
        return Err(unsupported(api, "プロセスのヒープ以外"));
    }
    if flags & !(HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY) != 0 {
        return Err(unsupported(api, "HEAP_NO_SERIALIZE・HEAP_ZERO_MEMORY 以外の旗"));
    }
    Ok(())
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
/// - 後: 8 バイトの境の、少なくとも `size` バイトのブロックを返す (HEAP_ZERO_MEMORY なら中身は 0)。確保できなければ ERROR_NOT_ENOUGH_MEMORY で NULL
/// - 変える: env, win.heap, win.allocations
/// - 失敗: 変えうる env, win.allocations — 領域を足す途中で止まる
fn heap_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [heap, flags, size]: [u32; 3]) -> Result<Reply, End> {
    check("HeapAlloc", heap, flags)?;
    match alloc_bytes(win, env, size, flags & HEAP_ZERO_MEMORY != 0)? {
        Some(start) => Ok(Reply::Return(start)),
        None => win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでない (NULL を含む) なら `End`
/// - 後: ブロックを `size` バイトに伸縮して先頭を返す。容量が足りるか後ろが空いていればその場で、他は新しいブロックへ前の中身 (前に頼まれた大きさと `size` の小さい方) を写して前を解放する。頼まれた大きさは縮めても覚え、HEAP_ZERO_MEMORY なら `[前に頼まれた大きさ, size)` を 0 にする (容量が変わらなくても)。確保できなければ ERROR_NOT_ENOUGH_MEMORY で NULL (前のブロックは残る) @test(the_heap_scenario_translated_matches_windows)
/// - 変える: env, win.heap, win.allocations
/// - 失敗: 変えうる env, win.heap, win.allocations — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
fn heap_re_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [heap, flags, block, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "HeapReAlloc";
    check(API, heap, flags)?;
    if size_of(win, block).is_none() {
        return Err(unsupported(API, "このヒープのブロックでない"));
    }
    match resize_bytes(win, env, block, size, flags & HEAP_ZERO_MEMORY != 0, true)? {
        Some(target) => Ok(Reply::Return(target)),
        None => win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでない (NULL を含む) なら `End`
/// - 後: ブロックに最後に頼まれた大きさ (容量ではない) を返す @test(the_heap_scenario_translated_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn heap_size(win: &mut Windows, _: &mut Env<'_>, _: At, [heap, flags, block]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "HeapSize";
    check(API, heap, flags)?;
    let size = size_of(win, block).ok_or(unsupported(API, "このヒープのブロックでない"))?;
    Ok(Reply::Return(size))
}

/// # 契約
/// - 前: なし
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでないなら `End`
/// - 後: NULL なら何もせず TRUE。他はブロックを解放して TRUE
/// - 変える: win.heap
/// - 失敗: 何も変えない
fn heap_free(win: &mut Windows, _: &mut Env<'_>, _: At, [heap, flags, block]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "HeapFree";
    check(API, heap, flags)?;
    if block == 0 {
        return Ok(Reply::Return(TRUE));
    }
    if size_of(win, block).is_none() {
        return Err(unsupported(API, "このヒープのブロックでない"));
    }
    free_bytes(win, block);
    Ok(Reply::Return(TRUE))
}
