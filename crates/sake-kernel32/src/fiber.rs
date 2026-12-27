//! ファイバー (kernel32 の `ConvertThreadToFiber`・`CreateFiber`・`SwitchToFiber` など): 一つのスレッドの上で、スタックと
//! レジスタの組を切り替えて動かす。
//!
//! 切り替えで替わるのは、レジスタ、スタックの範囲と例外の登録 (スレッド環境の欄)、FLS の欄と、互換層がゲストの関数を呼んで
//! いる途中の続き。最後のエラーと TLS はスレッドに残る。測った決まりは docs/measured/kernel32.md のファイバーの章。

#[cfg(kani)]
mod proofs;

use sake::win::leaf::Requests;
use sake::win::args::{DataLength, Flags};
use sake::end::End;
use sake::guest::Va;
use sake::pe::StackSizes;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::callback::FlsDone;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::env::abi;
use sake::win::env::abi::Guest;
use sake::win::error::WinError;
use sake::win::kernel32::vm::Origin;
use sake::win::kernel32::{Kernel32, fls, heap, needs};
use sake::win::stack::{Asked, reservation};
use sake::win::{Reply, state};
use sake::win::kernel32::fiber::{Act, Fiber, Floats, Place, Stack, Standing, TEB_FIBER, release};

/// ファイバーの関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "ConvertThreadToFiber", convert_thread_to_fiber),
    api!(Kernel32, "ConvertThreadToFiberEx", convert_thread_to_fiber_ex),
    api!(Kernel32, "ConvertFiberToThread", convert_fiber_to_thread),
    api!(Kernel32, "CreateFiber", create_fiber),
    api!(Kernel32, "CreateFiberEx", create_fiber_ex),
    api!(Kernel32, "DeleteFiber", delete_fiber),
    api!(Kernel32, "SwitchToFiber", switch_to_fiber),
    api!(Kernel32, "IsThreadAFiber", is_thread_a_fiber),
];

/// FIBER_FLAG_FLOAT_SWITCH: x87 と SSE の制御の値もファイバーごとに持つ。
const FLOAT_SWITCH: u32 = 1;

/// ファイバーの記録としてゲストに渡すブロックの大きさ。ゲストが読み書きしてよいのは先頭の引数だけ。
const RECORD: u32 = 0x40;

/// 新しいファイバーの始めの制御の値 (x87 は 53 ビットの精度、SSE は全ての例外を隠す)。
const FRESH_FLOATS: Floats = Floats { x87: 0x27F, sse: 0x1F80 };

/// `DeleteFiber` のすること。
///
/// # 契約
/// - 後: 動いていないファイバーは `Go`、今のファイバーは `Myself` @kani(fiber_acts)
const fn deleting(standing: Standing) -> Act {
    match standing {
        Standing::Current => Act::Myself,
        Standing::Ready | Standing::Ended => Act::Go,
        Standing::Elsewhere => Act::Refuse,
    }
}

/// フラグ `flags` が制御の値を持つファイバーを頼むか。
///
/// # 契約
/// - 拒む: 決まりの無いビットがあれば `None`
/// - 後: FIBER_FLAG_FLOAT_SWITCH なら真、0 なら偽 @kani(fiber_flags)
///
/// 篩型で絞らない: フラグはゲストの値で、u32 の全ての値をとる
const fn keeps_floats(flags: u32) -> Option<bool> {
    match flags {
        0 => Some(false),
        FLOAT_SWITCH => Some(true),
        _ => None,
    }
}

/// 今のファイバーが `current` のスレッドをファイバーにするときの、制御の値を持つか。
///
/// # 契約
/// - 拒む: 知らないフラグなら INVALID_PARAMETER、もうファイバーなら ALREADY_FIBER (フラグが先)
/// - 後: フラグの通り @kani(fiber_conversion)
///
/// 篩型で絞らない: フラグはゲストの値で、u32 の全ての値をとる
const fn converts(current: Option<u32>, flags: u32) -> Result<bool, WinError> {
    match (keeps_floats(flags), current) {
        (None, _) => Err(WinError::INVALID_PARAMETER),
        (Some(_), Some(_)) => Err(WinError::ALREADY_FIBER),
        (Some(keeps), None) => Ok(keeps),
    }
}

/// 今のファイバーが `current` のスレッドを普通のスレッドに戻すときの、放す記録。
///
/// # 契約
/// - 拒む: ファイバーでなければ ALREADY_THREAD
/// - 後: 今のファイバーの記録 @kani(fiber_conversion)
///
/// 篩型で絞らない: 番地はどの値でも
const fn reverts(current: Option<u32>) -> Result<u32, WinError> {
    match current {
        Some(record) => Ok(record),
        None => Err(WinError::ALREADY_THREAD),
    }
}

/// 今のファイバーが `current` のスレッドがファイバーか (`IsThreadAFiber` の答え)。
///
/// # 契約
/// - 後: ファイバーなら TRUE、他は FALSE @kani(fiber_conversion)
///
/// 篩型で絞らない: 番地はどの値でも
const fn is_fiber(current: Option<u32>) -> u32 {
    match current {
        Some(_) => TRUE,
        None => FALSE,
    }
}

/// 頼まれた大きさと実行ファイルのヘッダ `image` の値から決めた、スタックの大きさ (0 はヘッダの値)。
///
/// # 契約
/// - 後: 0 でない大きさはそのまま、0 はヘッダの値 @kani(fiber_stack_sizes)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
const fn sizes(image: StackSizes, commit: u32, reserve: u32) -> StackSizes {
    StackSizes { reserve: if reserve == 0 { image.reserve } else { reserve }, commit: if commit == 0 { image.commit } else { commit } }
}

/// 記録のブロックを取り、先頭に引数 `parameter` を書く。
///
/// # 契約
/// - 拒む: ヒープに書けなければ内部の不変条件の違反。取れなければ `None`
/// - 後: 先頭が `parameter` の、新しいブロックの番地 @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Option<u32>, End>)]
fn record(ctx: &mut Ctx<'_, '_, Kernel32>, parameter: u32) -> Result<Option<u32>, End> {
    let Some(record) = heap::alloc_bytes(ctx, RECORD, true)? else { return Ok(None) };
    let process = ctx.process();
    abi::write_u32(process, ctx.env(), Va::new(record), parameter).or_fault()?.map_err(|_| state("ファイバーの記録へ書けない"))?;
    Ok(Some(record))
}

/// 今のスレッドのスレッド環境の、ファイバーの欄に書く。
///
/// # 契約
/// - 拒む: スレッドの状態が無いか、書けなければ内部の不変条件の違反
/// - 後: 欄は `value` @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くために借りる。書けなければ欄は前のまま
///
/// 篩型で絞らない: 値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<(), End>)]
fn show_current(ctx: &mut Ctx<'_, '_, Kernel32>, value: u32) -> Result<(), End> {
    let teb = needs::teb(ctx)?;
    let process = ctx.process();
    abi::write_u32(process, ctx.env(), teb.wrapping_add(TEB_FIBER), value).or_fault()?.map_err(|_| state("スレッド環境へ書けない"))
}

/// # 契約
/// - 拒む: 下の `ConvertThreadToFiberEx` と同じ
/// - 後: フラグ 0 の `ConvertThreadToFiberEx` と同じ @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn convert_thread_to_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, (parameter,): (Va,)) -> Result<Reply, End> {
    convert_thread_to_fiber_ex(ctx, (parameter, Flags(0)))
}

/// # 契約
/// - 拒む: スレッド環境か記録に書けなければ内部の不変条件の違反
/// - 後: 今のスレッドをファイバーにして記録の番地を返す (最後のエラーは変えない)。知らないフラグなら INVALID_PARAMETER、もうファイバーなら ALREADY_FIBER、記録を取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記録を取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags)) -> Result<Reply, End>)]
fn convert_thread_to_fiber_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (parameter, flags): (Va, Flags)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let keeps = match converts(ctx.dll().fibers.current(thread), flags.0) {
        Ok(keeps) => keeps,
        Err(error) => return ctx.fail(error, 0),
    };
    let Some(made) = record(ctx, parameter.get())? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    show_current(ctx, made)?;
    let fibers = &mut ctx.dll_mut().fibers;
    fibers.known.insert(made, Fiber { floats: keeps.then_some(FRESH_FLOATS), place: Place::Running(thread) });
    fibers.current.insert(thread, made);
    Ok(Reply::Return(made))
}

/// # 契約
/// - 拒む: スレッド環境に書けないか、記録のブロックが無ければ内部の不変条件の違反
/// - 後: 今のファイバーの記録を放して普通のスレッドに戻し TRUE (スタックと FLS の欄はスレッドに残る)。ファイバーでなければ ALREADY_THREAD で FALSE @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッド環境に書いた後で止まる
fn convert_fiber_to_thread(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let record = match reverts(ctx.dll().fibers.current(thread)) {
        Ok(record) => record,
        Err(error) => return ctx.fail(error, FALSE),
    };
    show_current(ctx, 0)?;
    let fibers = &mut ctx.dll_mut().fibers;
    fibers.current.remove(&thread);
    fibers.known.remove(&record);
    heap::return_bytes(ctx, record, "ファイバーの記録のブロックが無い")?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 下の `CreateFiberEx` と同じ
/// - 後: 確定する大きさだけを頼む `CreateFiberEx` と同じ @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スタックを取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (大きさは中で確かめる)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (DataLength, Va, Va)) -> Result<Reply, End>)]
fn create_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, (stack, start, parameter): (DataLength, Va, Va)) -> Result<Reply, End> {
    create_fiber_ex(ctx, (stack, DataLength(0), Flags(0), start, parameter))
}

/// # 契約
/// - 拒む: スタックか記録に書けなければ内部の不変条件の違反
/// - 後: スタックを取り、最初の切り替えで `start` から始まるファイバーを作って記録の番地を返す。知らないフラグなら INVALID_PARAMETER、スタックが入らない大きさなら [`reservation`] のエラー、取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スタックを取った後で止まる
///
/// 篩型で絞らない: 引数はどの値でも (大きさは中で確かめる)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (DataLength, DataLength, Flags, Va, Va)) -> Result<Reply, End>)]
fn create_fiber_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (commit, reserve, flags, start, parameter): (DataLength, DataLength, Flags, Va, Va)) -> Result<Reply, End> {
    let Some(keeps) = keeps_floats(flags.0) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    let len = match reservation(sizes(ctx.core().stack, commit.0, reserve.0), Asked::Commit(0)) {
        Ok(len) => len,
        Err(error) => return ctx.fail(error, 0),
    };
    let Ok(allocation) = needs::allocate(ctx, len, Origin::Stack)? else { return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0) };
    let Some(made) = record(ctx, parameter.get())? else {
        needs::release(ctx, allocation)?;
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
    };
    let stack = Stack { allocation, top: allocation.wrapping_add(len.get()).get(), limit: allocation.get() };
    ctx.dll_mut().fibers.known.insert(made, Fiber { floats: keeps.then_some(FRESH_FLOATS), place: Place::Fresh { start: start.get(), parameter: parameter.get(), stack } });
    Ok(Reply::Return(made))
}

/// # 契約
/// - 拒む: 知らない番地と、他のスレッドの上で動いているファイバーは `End`
/// - 後: 今のファイバーならスレッドを終了コード 1 で終える。他は FLS の後始末を呼んでから、スタックと記録を放す @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 放す途中で止まる
///
/// 篩型で絞らない: 番地はゲストの値で、表に無ければ止める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Requests, (Va,)) -> Result<Reply, End>)]
fn delete_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, requests: Requests<'_, '_>, (record,): (Va,)) -> Result<Reply, End> {
    const API: &str = "DeleteFiber";
    let thread = ctx.thread();
    let place = &ctx.dll().fibers.known.get(&record.get()).ok_or(unsupported(API, Kernel32Case::FiberUnknown))?.place;
    match deleting(place.standing(thread)) {
        Act::Myself => return needs::end_thread(ctx, requests, 1),
        Act::Refuse => return Err(unsupported(API, Kernel32Case::FiberElsewhere)),
        Act::Go => {}
    }
    let pending = fls::listed(ctx.dll_mut().fls.fiber_ends(record.get()));
    match fls::cleanups(pending, FlsDone::Fiber(record.get())) {
        Some(reply) => Ok(reply),
        None => release(ctx, record.get()),
    }
}

/// 切り替えの頼み ([`Windows::switch_fiber`] が扱う)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
const fn switch_to_fiber(_: &mut Ctx<'_, '_, Kernel32>, (record,): (Va,)) -> Result<Reply, End> {
    Ok(Reply::Fiber(record.get()))
}

/// # 契約
/// - 拒む: なし
/// - 後: 今のスレッドがファイバーなら TRUE、他は FALSE。最後のエラーは変えない @test(sake::guests fiber::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn is_thread_a_fiber(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(is_fiber(ctx.dll().fibers.current(ctx.thread()))))
}
