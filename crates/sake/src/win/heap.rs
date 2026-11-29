//! プロセスのヒープ (kernel32 の `GetProcessHeap`・`HeapAlloc`・`HeapReAlloc`・`HeapFree`)。
//!
//! ブロックの覚えはホストに置き、ゲストのメモリには中身だけを置く。領域は 1 MiB ずつ (それより
//! 大きい要求はその大きさで) 取り、ブロックは 8 バイトの境に揃える (Windows 実機の 32 ビットの
//! ヒープと同じ揃え。guest/heap.golden)。FreeType の Windows の ftsystem.c は、プロセスのヒープに
//! 確保・伸縮・解放を頼む。

use std::collections::BTreeMap;

use kome::Prot;

use super::api::{Api, At, TRUE, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::{PAGE, Va, align_up, host_len};

/// ヒープの関数。
pub static APIS: [Api; 4] = [
    api!("kernel32", "GetProcessHeap", get_process_heap, 0),
    api!("kernel32", "HeapAlloc", heap_alloc, 3),
    api!("kernel32", "HeapReAlloc", heap_re_alloc, 4),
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

/// プロセスのヒープの覚え: 空いた範囲と使っているブロック (先頭から大きさへ)。
#[derive(Debug, Default)]
pub(super) struct Heap {
    free: BTreeMap<u32, u32>,
    used: BTreeMap<u32, u32>,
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

    /// `len` バイトの空いた範囲を先頭から探して取る。無ければ `None`。
    ///
    /// # 契約
    /// - 前: `len` は 8 の倍数
    /// - 拒む: 足りる空いた範囲が無ければ `None` で何も変えない
    /// - 後: 最も低い足りる範囲の先頭から `len` バイトを使っているブロックにし、その先頭を返す @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
    fn take(&mut self, len: u32) -> Option<u32> {
        let (&start, &size) = self.free.iter().find(|(_, size)| **size >= len)?;
        self.free.remove(&start);
        if size > len {
            self.free.insert(start.saturating_add(len), size.saturating_sub(len));
        }
        self.used.insert(start, len);
        Some(start)
    }

    /// ブロックのすぐ後ろの空いた範囲を使って、ブロックを `len` バイトへその場で伸ばす。
    ///
    /// # 契約
    /// - 前: `start` は使っているブロック、`len` は 8 の倍数でその大きさより大きい
    /// - 拒む: すぐ後ろに足りる空いた範囲が無ければ `false` で何も変えない
    /// - 後: ブロックを `len` バイトにし、残りを空いた範囲に戻して `true` @test(the_heap_scenario_translated_matches_windows)
    /// - 変える: self.free, self.used
    fn grow_in_place(&mut self, start: u32, have: u32, len: u32) -> bool {
        let next = start.saturating_add(have);
        let Some(&size) = self.free.get(&next) else { return false };
        let need = len.saturating_sub(have);
        if size < need {
            return false;
        }
        self.free.remove(&next);
        if size > need {
            self.free.insert(next.saturating_add(need), size.saturating_sub(need));
        }
        self.used.insert(start, len);
        true
    }
}

/// 要求の大きさを 8 の倍数のブロックの大きさにする (0 は 8)。大きすぎれば `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 揃えると 32 ビットを超えれば `None`
/// - 後: `size` 以上の最も小さい 8 の倍数 (0 なら 8) @test(the_heap_scenario_translated_matches_windows)
fn block_len(size: u32) -> Option<u32> {
    align_up(size.max(1), ALIGN)
}

/// 揃えた `len` バイトのブロックを取る。空いた範囲が足りなければ領域を足す。取れなければ `None`。
///
/// # 契約
/// - 前: `len` は 8 の倍数
/// - 拒む: 領域を確保できなければ `None` (ヒープは前のまま)
/// - 後: 新しいブロックの先頭。足した領域は読み書きできる
/// - 変える: env, win.heap
/// - 失敗: 変えうる env — 場所を探して確保する途中で止まる
fn allocate(win: &mut Windows, env: &mut Env<'_>, len: u32) -> Result<Option<u32>, End> {
    if let Some(start) = win.heap.take(len) {
        return Ok(Some(start));
    }
    let Some(chunk) = align_up(len.max(CHUNK), PAGE) else { return Ok(None) };
    let Some(base) = win.find_user(env, chunk)? else { return Ok(None) };
    if env.commit(win.process, base, chunk, Prot::READ_WRITE)?.is_err() {
        return Ok(None);
    }
    win.heap.release(base.get(), chunk);
    Ok(win.heap.take(len))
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
/// - 変える: env, win.heap
/// - 失敗: 変えうる env — 領域を足す途中で止まる
fn heap_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [heap, flags, size]: [u32; 3]) -> Result<Reply, End> {
    check("HeapAlloc", heap, flags)?;
    let Some(len) = block_len(size) else { return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0) };
    let Some(start) = allocate(win, env, len)? else { return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0) };
    if flags & HEAP_ZERO_MEMORY != 0 {
        zero(win, env, start, len)?;
    }
    Ok(Reply::Return(start))
}

/// # 契約
/// - 前: なし
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでない (NULL を含む) なら `End`
/// - 後: ブロックを `size` バイトに伸縮して先頭を返す。縮めるか後ろが空いていればその場で、他は新しいブロックへ前の中身を写して前を解放する。HEAP_ZERO_MEMORY なら伸ばした部分は 0。確保できなければ ERROR_NOT_ENOUGH_MEMORY で NULL (前のブロックは残る)
/// - 変える: env, win.heap
/// - 失敗: 変えうる env, win.heap — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
fn heap_re_alloc(win: &mut Windows, env: &mut Env<'_>, at: At, [heap, flags, block, size]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "HeapReAlloc";
    check(API, heap, flags)?;
    let have = *win.heap.used.get(&block).ok_or(unsupported(API, "このヒープのブロックでない"))?;
    let Some(len) = block_len(size) else { return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0) };
    if len <= have {
        if len < have {
            win.heap.used.insert(block, len);
            win.heap.release(block.saturating_add(len), have.saturating_sub(len));
        }
        return Ok(Reply::Return(block));
    }
    let target = if win.heap.grow_in_place(block, have, len) {
        block
    } else {
        let Some(moved) = allocate(win, env, len)? else { return win.fail(env, at.thread, WinError::NOT_ENOUGH_MEMORY, 0) };
        let mut bytes = vec![0u8; host_len(have)];
        env.mem(win.process, |mem| {
            mem.read(Va::new(block), &mut bytes)?;
            mem.write(Va::new(moved), &bytes)
        })?
        .map_err(|_| super::state("ヒープの領域を写せない"))?;
        win.heap.used.remove(&block);
        win.heap.release(block, have);
        moved
    };
    if flags & HEAP_ZERO_MEMORY != 0 {
        zero(win, env, target.saturating_add(have), len.saturating_sub(have))?;
    }
    Ok(Reply::Return(target))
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
    let len = win.heap.used.remove(&block).ok_or(unsupported(API, "このヒープのブロックでない"))?;
    win.heap.release(block, len);
    Ok(Reply::Return(TRUE))
}
