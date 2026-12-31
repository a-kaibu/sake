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

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::heap::seat::heap_seat;
use sake::win::step::Answer;
use sake_kernel32_core::memory::heaps::entry::{self, HeapAlloc, HeapCompact, HeapFree, HeapLock, HeapReAlloc, HeapValidate, InTurn};

/// ヒープの関数。
pub static APIS: [Api; 12] = [
    api!(Kernel32, "GetProcessHeap", pure(heap_seat) entry::get_process_heap),
    api!(Kernel32, "HeapAlloc", step(heap_seat) InTurn<HeapAlloc>),
    api!(Kernel32, "HeapReAlloc", step(heap_seat) InTurn<HeapReAlloc>),
    api!(Kernel32, "HeapSize", pure(heap_seat) entry::heap_size),
    api!(Kernel32, "HeapFree", step(heap_seat) InTurn<HeapFree>),
    api!(Kernel32, "HeapCreate", pure(heap_seat) entry::heap_create),
    api!(Kernel32, "HeapDestroy", pure(heap_seat) entry::heap_destroy),
    api!(Kernel32, "HeapCompact", step(heap_seat) InTurn<HeapCompact>),
    api!(Kernel32, "HeapValidate", narrow step(heap_seat) InTurn<HeapValidate>),
    api!(Kernel32, "HeapLock", narrow step(heap_seat) InTurn<HeapLock>),
    api!(Kernel32, "HeapUnlock", narrow pure(heap_seat) entry::heap_unlock),
    api!(Kernel32, "HeapWalk", narrow pure(heap_seat) entry::heap_walk),
];

/// 一手の答えを返事にする。
pub(crate) fn answered(ctx: &mut Ctx<'_, '_, Kernel32>, answer: Answer) -> Result<Reply, End> {
    match answer.error {
        Some(error) => ctx.fail(error, answer.value),
        None => Ok(Reply::Return(answer.value)),
    }
}
