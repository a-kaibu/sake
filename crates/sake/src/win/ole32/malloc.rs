//! 作業の割り当て器 (ole32 の `CoGetMalloc` と IMalloc、shell32 の `SHGetMalloc` も同じもの)。
//!
//! 全て Windows 実機 (guest/shmalloc.golden) で測った。
//! - CoGetMalloc(1) と SHGetMalloc は S_OK で、何度呼んでも同じ一つの IMalloc を書く。最後のエラーは変えない。
//! - AddRef と Release はいつも 1 を返す (オブジェクトはプロセスに一つで消えない)。
//! - Alloc(n) は 8 バイトの境の、プロセスのヒープのブロック (n が 0 でも NULL でない)。GetSize は頼んだ大きさ、NULL は
//!   0xFFFFFFFF。DidAlloc はそのブロックに 1、NULL に -1、ブロックでない番地 (スタック) に 0。
//! - Realloc はブロックを伸ばして前の中身を残す。NULL の Realloc は新しいブロック。Free(NULL) と HeapMinimize は何もしない。
//! - CoTaskMemAlloc と CoTaskMemFree は同じヒープの Alloc と Free (guest/comdsound.golden の alloc・free)。
//! - どの関数も最後のエラーを変えない。

use crate::win::cases::Ole32Case;
use crate::win::api::{Api, api, unsupported};
use crate::win::ole32::com::{Interface, S_OK, Slot, com_out};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::end::End;

#[cfg(kani)]
mod proofs;

/// 割り当て器の関数。
pub static APIS: [Api; 3] = [
    api!(Ole32, "CoGetMalloc", co_get_malloc),
    api!(Ole32, "CoTaskMemAlloc", co_task_mem_alloc),
    api!(Ole32, "CoTaskMemFree", co_task_mem_free),
];

/// IMalloc (objidl.h の宣言の順)。
pub static IMALLOC: Interface = Interface {
    module: crate::win::api::Dll::Ole32,
    name: "IMalloc",
    slots: &[
        Slot::Missing("IMalloc::QueryInterface"),
        Slot::Api(api!(Ole32, "IMalloc::AddRef", malloc_ref)),
        Slot::Api(api!(Ole32, "IMalloc::Release", malloc_release)),
        Slot::Api(api!(Ole32, "IMalloc::Alloc", malloc_alloc)),
        Slot::Api(api!(Ole32, "IMalloc::Realloc", malloc_realloc)),
        Slot::Api(api!(Ole32, "IMalloc::Free", malloc_free)),
        Slot::Api(api!(Ole32, "IMalloc::GetSize", malloc_get_size)),
        Slot::Api(api!(Ole32, "IMalloc::DidAlloc", malloc_did_alloc)),
        Slot::Api(api!(Ole32, "IMalloc::HeapMinimize", malloc_heap_minimize)),
    ],
};

/// CoGetMalloc の dwMemContext に渡す MEMCTX_TASK (他の値は予約で、Windows で測っていない)。
const MEMCTX_TASK: u32 = 1;
/// AddRef と Release の答え (guest/shmalloc.golden の ref.*)。
const MALLOC_REFS: u32 = 1;
/// GetSize の NULL の答え (guest/shmalloc.golden の size.null)。
const NULL_SIZE: u32 = u32::MAX;

/// IMalloc::DidAlloc の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    /// NULL (-1)。
    Null,
    /// この割り当て器のブロック (1)。
    Ours,
    /// ブロックでない番地 (0)。
    Other,
}

/// DidAlloc の答えの語。
///
/// # 契約
/// - 後: NULL は 0xFFFFFFFF (-1)、ブロックは 1、他は 0 (guest/shmalloc.golden の did.*) @test(sake::guests shmalloc::the_default_host_matches_windows) @kani(ole32_malloc_answers)
/// - 変える: なし
///
/// 篩型で絞らない: 列挙はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(Did) -> u32)]
#[must_use]
pub const fn did_word(did: Did) -> u32 {
    match did {
        Did::Null => u32::MAX,
        Did::Ours => 1,
        Did::Other => 0,
    }
}

/// 番地 `block` と、それがプロセスのヒープの使っているブロックか `ours` からの DidAlloc の答え。
///
/// # 契約
/// - 後: NULL は `Null`、ブロックなら `Ours`、他は `Other` @test(sake::guests shmalloc::the_default_host_matches_windows) @kani(ole32_malloc_answers)
/// - 変える: なし
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, bool) -> Did)]
#[must_use]
pub const fn did_of(block: u32, ours: bool) -> Did {
    if block == 0 {
        Did::Null
    } else if ours {
        Did::Ours
    } else {
        Did::Other
    }
}

/// プロセスにただ一つの IMalloc の番地 (無ければ作って覚える)。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: 前に作った IMalloc があればその番地、無ければ新しく作って覚えた番地 @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる (覚えるのは作った後)
///
/// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>) -> Result<u32, End>)]
pub(in crate::win) fn the_malloc(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<u32, End> {
    if let Some(malloc) = ctx.dll().malloc {
        return Ok(malloc);
    }
    let malloc = ctx.com_object(&IMALLOC)?;
    ctx.dll_mut().malloc = Some(malloc);
    Ok(malloc)
}

/// # 契約
/// - 拒む: MEMCTX_TASK でない文脈 (Windows で測っていない)、NULL か書けない出力先なら `End`。区画が尽きれば `Limit`
/// - 後: プロセスにただ一つの IMalloc を出力先へ書いて S_OK。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — IMalloc を作った後で書けずに止まる (IMalloc は残る)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn co_get_malloc(ctx: &mut Ctx<'_, '_, Ole32>, (context, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CoGetMalloc";
    if !task_context(context) {
        return Err(unsupported(API, Ole32Case::OtherMemoryContext));
    }
    let malloc = the_malloc(ctx)?;
    com_out(ctx.process(), ctx.env(), API, out, &malloc.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// CoTaskMemAlloc — IMalloc::Alloc と同じブロック。
///
/// # 契約
/// - 拒む: ヒープの領域を足す途中の失敗なら `End`
/// - 後: プロセスのヒープの `size` バイトのブロック (取れなければ NULL)。最後のエラーは変えない @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープの領域を足す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn co_task_mem_alloc(ctx: &mut Ctx<'_, '_, Ole32>, (size,): (u32,)) -> Result<Reply, End> {
    let block = super::needs::heap_alloc(ctx, size)?;
    Ok(Reply::Return(block.unwrap_or(0)))
}

/// CoTaskMemFree — IMalloc::Free と同じ。
///
/// # 契約
/// - 拒む: NULL でもブロックでもない番地 (Windows で測っていない) なら `End`
/// - 後: NULL なら何もしない。他はブロックを解放する。最後のエラーは変えない @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックでなければヒープは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn co_task_mem_free(ctx: &mut Ctx<'_, '_, Ole32>, (block,): (u32,)) -> Result<Reply, End> {
    free_task_block(ctx, "CoTaskMemFree", block)
}

/// 割り当て器のブロック `block` を返す (IMalloc::Free と CoTaskMemFree)。
///
/// # 契約
/// - 拒む: NULL でもブロックでもない番地 (Windows で測っていない) なら `End`
/// - 後: NULL なら何もしない。他はブロックを解放する。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows) @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックでなければヒープは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<Reply, End>)]
pub(super) fn free_task_block(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, block: u32) -> Result<Reply, End> {
    let freed = block != 0 && super::needs::heap_free(ctx, block);
    freed_or_null(block, freed).map_err(|case| unsupported(api, case))?;
    Ok(Reply::Return(0))
}

/// 番地 `block` の解放を受けるか (`freed` はヒープのブロックとして解放できたか)。
///
/// # 契約
/// - 拒む: NULL でなく、ブロックとして解放できなかった番地は `NotHeapBlock`
/// - 後: NULL か、解放できたブロックなら `Ok` @kani(ole32_task_free)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, bool) -> Result<(), Ole32Case>)]
const fn freed_or_null(block: u32, freed: bool) -> Result<(), Ole32Case> {
    if block == 0 || freed { Ok(()) } else { Err(Ole32Case::NotHeapBlock) }
}

/// `this` がこのプロセスの IMalloc かを確かめる。
///
/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: 何も返さない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&Ole32, &str, u32) -> Result<(), End>)]
fn check_malloc(ole32: &Ole32, api: &'static str, this: u32) -> Result<(), End> {
    if is_malloc(ole32.malloc, this) { Ok(()) } else { Err(unsupported(api, Ole32Case::NotMalloc)) }
}

/// `this` が覚えた IMalloc `malloc` か (CoGetMalloc・SHGetMalloc が書いた番地だけを IMalloc の全ての関数が受ける)。
///
/// # 契約
/// - 後: IMalloc を作っていて、その番地が `this` なら真 @kani(ole32_malloc_gate)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(Option<u32>, u32) -> bool)]
const fn is_malloc(malloc: Option<u32>, this: u32) -> bool {
    matches!(malloc, Some(malloc) if malloc == this)
}

/// CoGetMalloc の文脈 `context` が Windows で測った MEMCTX_TASK か。
///
/// # 契約
/// - 後: `context` が 1 なら真 @kani(ole32_malloc_gate)
///
/// 篩型で絞らない: 文脈はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
const fn task_context(context: u32) -> bool {
    context == MEMCTX_TASK
}

/// AddRef。
///
/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: 1。何も変えない (guest/shmalloc.golden の ref.*) @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn malloc_ref(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (u32,)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::AddRef", this)?;
    Ok(Reply::Return(MALLOC_REFS))
}

/// Release。
///
/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: 1。IMalloc は消えず何も変えない (guest/shmalloc.golden の ref.release*) @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn malloc_release(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (u32,)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::Release", this)?;
    Ok(Reply::Return(MALLOC_REFS))
}

/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: プロセスのヒープの `size` バイトのブロック (取れなければ NULL)。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープの領域を足す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn malloc_alloc(ctx: &mut Ctx<'_, '_, Ole32>, (this, size): (u32, u32)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::Alloc", this)?;
    let block = super::needs::heap_alloc(ctx, size)?;
    Ok(Reply::Return(block.unwrap_or(0)))
}

/// # 契約
/// - 拒む: IMalloc でない、ブロックでない番地、NULL でないブロックの大きさ 0 (Windows で測っていない) なら `End`
/// - 後: NULL なら新しいブロック。他はブロックを `size` バイトへ伸縮して (動けば前の中身を写して) その先頭。取れなければ NULL で前のブロックは残る。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックを取った後で写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn malloc_realloc(ctx: &mut Ctx<'_, '_, Ole32>, (this, block, size): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IMalloc::Realloc";
    check_malloc(ctx.dll(), API, this)?;
    if block == 0 {
        let fresh = super::needs::heap_alloc(ctx, size)?;
        return Ok(Reply::Return(fresh.unwrap_or(0)));
    }
    if size == 0 {
        return Err(unsupported(API, Ole32Case::ReallocToZero));
    }
    if super::needs::heap_size(ctx, block).is_none() {
        return Err(unsupported(API, Ole32Case::NotHeapBlock));
    }
    let moved = super::needs::heap_resize(ctx, block, size)?;
    Ok(Reply::Return(moved.unwrap_or(0)))
}

/// # 契約
/// - 拒む: IMalloc でない、NULL でもブロックでもない番地 (Windows で測っていない) なら `End`
/// - 後: NULL なら何もしない。他はブロックを解放する。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックでなければヒープは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn malloc_free(ctx: &mut Ctx<'_, '_, Ole32>, (this, block): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IMalloc::Free";
    check_malloc(ctx.dll(), API, this)?;
    free_task_block(ctx, API, block)
}

/// # 契約
/// - 拒む: IMalloc でない、NULL でもブロックでもない番地 (Windows で測っていない) なら `End`
/// - 後: NULL は 0xFFFFFFFF、ブロックは頼まれた大きさ。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ヒープは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn malloc_get_size(ctx: &mut Ctx<'_, '_, Ole32>, (this, block): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IMalloc::GetSize";
    check_malloc(ctx.dll(), API, this)?;
    if block == 0 {
        return Ok(Reply::Return(NULL_SIZE));
    }
    let size = super::needs::heap_size(ctx, block).ok_or(unsupported(API, Ole32Case::NotHeapBlock))?;
    Ok(Reply::Return(size))
}

/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: NULL は -1、プロセスのヒープのブロックは 1、他は 0。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ヒープは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32, u32)) -> Result<Reply, End>)]
fn malloc_did_alloc(ctx: &mut Ctx<'_, '_, Ole32>, (this, block): (u32, u32)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::DidAlloc", this)?;
    let ours = block != 0 && super::needs::heap_size(ctx, block).is_some();
    Ok(Reply::Return(did_word(did_of(block, ours))))
}

/// # 契約
/// - 拒む: IMalloc でなければ `End`
/// - 後: 何もしない (戻り値の無い関数)。最後のエラーは変えない @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (u32,)) -> Result<Reply, End>)]
fn malloc_heap_minimize(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (u32,)) -> Result<Reply, End> {
    check_malloc(ctx.dll(), "IMalloc::HeapMinimize", this)?;
    Ok(Reply::Return(0))
}
