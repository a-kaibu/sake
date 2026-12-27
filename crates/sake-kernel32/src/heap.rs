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

pub mod information;
pub mod serial;

use sake_kernel32_core::memory::heaps::calls::{Created, Reallocated};
use sake_kernel32_core::memory::heaps::Target;
use sake_kernel32_core::memory::heaps::PROCESS_HEAP;
use sake::win::api::{Api, api};
use sake::win::args::{Flags, HeapHandle};
use sake::win::portable::ByteSize;
use sake::win::Reply;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::heap::serial::serialized;
use sake::win::kernel32::heap::with_arena;
use sake::win::step::{Answer, Halt};
use sake_kernel32_core::memory::heaps::Arena;

/// ヒープの関数。
pub static APIS: [Api; 12] = [
    api!(Kernel32, "GetProcessHeap", portable get_process_heap),
    api!(Kernel32, "HeapAlloc", portable heap_alloc),
    api!(Kernel32, "HeapReAlloc", portable heap_re_alloc),
    api!(Kernel32, "HeapSize", portable heap_size),
    api!(Kernel32, "HeapFree", portable heap_free),
    api!(Kernel32, "HeapCreate", portable heap_create),
    api!(Kernel32, "HeapDestroy", portable heap_destroy),
    api!(Kernel32, "HeapCompact", portable heap_compact),
    api!(Kernel32, "HeapValidate", heap_validate),
    api!(Kernel32, "HeapLock", crate::heap::serial::heap_lock),
    api!(Kernel32, "HeapUnlock", crate::heap::serial::heap_unlock),
    api!(Kernel32, "HeapWalk", crate::heap::serial::heap_walk),
];

/// 確保の失敗を例外で知らせる。
const fn get_process_heap(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(PROCESS_HEAP))
}

/// ハンドルと旗を確かめ、ヒープの錠を待ってから、ヒープの処理 `act` の答えを返す。
pub(crate) fn served(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, HeapHandle(heap): HeapHandle, Flags(flags): Flags, act: impl FnOnce(&mut Arena<'_>, Target) -> Result<Answer, Halt>) -> Result<Reply, End> {
    with_arena(ctx, api, |arena| arena.heaps.which(Target { heap, flags }))?;
    if let Some(reply) = serialized(ctx, HeapHandle(heap), Flags(flags))? {
        return Ok(reply);
    }
    let answer = with_arena(ctx, api, |arena| act(arena, Target { heap, flags }))?;
    answered(ctx, answer)
}

pub(crate) fn answered(ctx: &mut Ctx<'_, '_, Kernel32>, answer: Answer) -> Result<Reply, End> {
    match answer.error {
        Some(error) => ctx.fail(error, answer.value),
        None => Ok(Reply::Return(answer.value)),
    }
}

fn heap_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, size): (HeapHandle, Flags, ByteSize)) -> Result<Reply, End> {
    served(ctx, "HeapAlloc", heap, flags, |arena, target| arena.heap_alloc(target, size.0))
}

fn heap_re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block, size): (HeapHandle, Flags, Va, ByteSize)) -> Result<Reply, End> {
    served(ctx, "HeapReAlloc", heap, flags, |arena, target| arena.heap_re_alloc(target, Reallocated { block: block.get(), size: size.0 }))
}

fn heap_size(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (HeapHandle, Flags, Va)) -> Result<Reply, End> {
    let answer = with_arena(ctx, "HeapSize", |arena| arena.heap_size(Target { heap: heap.0, flags: flags.0 }, block.get()))?;
    answered(ctx, answer)
}

fn heap_free(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (HeapHandle, Flags, Va)) -> Result<Reply, End> {
    served(ctx, "HeapFree", heap, flags, |arena, target| arena.heap_free(target, block.get()))
}

fn heap_validate(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block): (HeapHandle, Flags, Va)) -> Result<Reply, End> {
    served(ctx, "HeapValidate", heap, flags, |arena, target| arena.heap_validate(target, block.get()))
}

fn heap_compact(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags): (HeapHandle, Flags)) -> Result<Reply, End> {
    const API: &str = "HeapCompact";
    with_arena(ctx, API, |arena| arena.heaps.which(Target { heap: heap.0, flags: 0 }))?;
    if let Some(reply) = serialized(ctx, heap, flags)? {
        return Ok(reply);
    }
    let answer = with_arena(ctx, API, |arena| arena.heap_compact(Target { heap: heap.0, flags: flags.0 }))?;
    answered(ctx, answer)
}

fn heap_create(ctx: &mut Ctx<'_, '_, Kernel32>, (options, initial, maximum): (Flags, ByteSize, ByteSize)) -> Result<Reply, End> {
    let answer = with_arena(ctx, "HeapCreate", |arena| arena.heap_create(Created { options: options.0, initial: initial.0, maximum: maximum.0 }))?;
    answered(ctx, answer)
}

fn heap_destroy(ctx: &mut Ctx<'_, '_, Kernel32>, (heap,): (HeapHandle,)) -> Result<Reply, End> {
    crate::heap::serial::destroyed(ctx, heap.0)?;
    let answer = with_arena(ctx, "HeapDestroy", |arena| arena.heap_destroy(heap.0))?;
    answered(ctx, answer)
}
