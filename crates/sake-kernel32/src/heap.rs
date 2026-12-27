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

use sake::win::portable::ByteSize;
use sake::win::kernel32::heap::Resizing;
use sake_geom::Span;
use sake::win::args::{Flags, HeapHandle};
use sake::win::cases::Kernel32Case;
use sake_kernel32_core::memory::heap::Heap;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::end::End;
use sake::guest::{PAGE, Va, align_up};
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::heap::serial::serialized;
use sake::win::kernel32::heap::{HEAP_NO_SERIALIZE, HEAP_ZERO_MEMORY, Made, PROCESS_HEAP, Reserved, Which, check, heap_alloc, heap_free, heap_size, refuse_raising, resize_in, size_in};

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
const HEAP_GENERATE_EXCEPTIONS: u32 = 0x0000_0004;

/// `HeapCompact` の答えを変えないと測った旗 (guest/heapcompact.golden の flags.*)。
const COMPACT_FLAGS: u32 = 0x8004_001F;

/// HeapCreate のヒープの見出し (区画の先頭のページ、ブロックに使わない)。
const HEADER: u32 = PAGE;

/// 伸びるヒープの初めの区画で、初めの大きさ (64 KiB に切り上げ) の後ろに予約する長さ。
const GROWABLE_RESERVE: u32 = 0x1_0000;

/// 伸びるヒープの初めの区画の確保の粒度。
const GRANULE: u32 = 0x1_0000;

/// プロセスのヒープのハンドル (いつも同じ)。
const fn get_process_heap(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(PROCESS_HEAP))
}

/// # 契約
/// - 拒む: [`check`] の拒むヒープと旗、このヒープのブロックでない (NULL を含む) なら `End`
/// - 後: ブロックを `size` バイトに伸縮して先頭を返す。容量が足りるか後ろが空いていればその場で、他は同じヒープの新しいブロックへ前の中身 (前に頼まれた大きさと `size` の小さい方) を写して前を解放する。頼まれた大きさは縮めても覚え、HEAP_ZERO_MEMORY なら `[前に頼まれた大きさ, size)` を 0 にする (容量が変わらなくても)。確保できなければ ERROR_NOT_ENOUGH_MEMORY で NULL (前のブロックは残る) @test(the_heap_scenario_translated_matches_windows) @test(sake::guests heapcreate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックを取った後で写す途中で止まる
/// - 順序: 新しいブロックへ写してから前のブロックを解放する
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (HeapHandle, Flags, Va, ByteSize)) -> Result<Reply, End>)]
fn heap_re_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, (heap, flags, block, size): (HeapHandle, Flags, Va, ByteSize)) -> Result<Reply, End> {
    const API: &str = "HeapReAlloc";
    let which = check(ctx, API, heap, flags)?;
    if let Some(reply) = serialized(ctx, heap, flags)? {
        return Ok(reply);
    }
    if size_in(ctx, which, block.get()).is_none() {
        return Err(unsupported(API, Kernel32Case::NotThisHeapBlock));
    }
    if let Some(target) = resize_in(ctx, which, block.get(), Resizing { size: size.0, zeroed: flags.0 & HEAP_ZERO_MEMORY != 0, may_move: true })? {
        return Ok(Reply::Return(target));
    }
    refuse_raising(ctx, API, which)?;
    ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0)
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
    let which = check(ctx, "HeapValidate", heap, flags)?;
    if let Some(reply) = serialized(ctx, heap, flags)? {
        return Ok(reply);
    }
    let sound = block.get() == 0 || size_in(ctx, which, block.get()).is_some();
    Ok(Reply::Return(if sound { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: HEAP_NO_SERIALIZE・HEAP_GENERATE_EXCEPTIONS 以外の選択、1 ページ以下の伸びないヒープ、区画を取れなければ `End`
/// - 後: 64 KiB の境の区画を予約して初めの大きさ (ページに切り上げ、少なくとも 1 ページ) を確定し、その先頭をハンドルにして返す (最後のエラーは変えない)。HEAP_GENERATE_EXCEPTIONS は覚えるだけで、確保が成功する間の答えを変えない (guest/heapcreate.golden の raises)。先頭のページはブロックに使わない。最大の大きさが 0 なら初めの大きさを 64 KiB に切り上げて 64 KiB 足した区画の伸びるヒープ、他は初めの大きさと最大の大きい方の区画だけの伸びないヒープ @test(sake::guests heapcreate::the_default_host_matches_windows) @test(sake::guests heapcommit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を確定する途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, ByteSize, ByteSize)) -> Result<Reply, End>)]
fn heap_create(ctx: &mut Ctx<'_, '_, Kernel32>, (options, initial, maximum): (Flags, ByteSize, ByteSize)) -> Result<Reply, End> {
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
    let base = needs::reserve_committing(ctx, needs::Reserving { len, commit }, sake::win::kernel32::vm::Origin::CreatedHeap)?.map_err(|_| unsupported(API, Kernel32Case::SlotsExhausted))?;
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
    crate::heap::serial::destroyed(ctx, heap.0)?;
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
    let which = check(ctx, API, heap, Flags(0))?;
    if let Some(reply) = serialized(ctx, heap, flags)? {
        return Ok(reply);
    }
    let heaps = &ctx.dll().heaps;
    let longest = match which {
        Which::Process => heaps.process.longest_free(0),
        Which::Made(handle) => {
            let made = heaps.made.get(&handle).ok_or(sake::win::state("作ったヒープでない"))?;
            made.heap.longest_free(made.reserved.end.saturating_sub(made.reserved.committed))
        }
    };
    if longest == 0 { Err(unsupported(API, Kernel32Case::HeapWithoutFreeSpace)) } else { Ok(Reply::Return(longest)) }
}
