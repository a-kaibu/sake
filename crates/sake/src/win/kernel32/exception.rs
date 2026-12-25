//! 未処理の例外の関数 (kernel32 の `SetUnhandledExceptionFilter`・`UnhandledExceptionFilter`) と、ベクタ化されたハンドラの登録
//! (`AddVectoredExceptionHandler`・`AddVectoredContinueHandler` と取り外し。[`crate::win::kernel32::seh::vectored`])。
//!
//! 置いた関数を覚え、前の関数を返す (初めは NULL)。関数が置いてあるときに例外がどのハンドラにも
//! 処理されなければ、配送がその関数を呼んで続きを決める ([`crate::win::kernel32::seh`]、guest/modules.golden・
//! guest/seh.golden・guest/sehunhandled.golden)。

#[cfg(kani)]
mod proofs;

use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::Reply;
use crate::win::callback::{Arg, Callback, Then};
use crate::end::End;
use crate::win::state;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::seh::vectored::{List, Place};

/// 未処理の例外の関数とベクタ化されたハンドラ。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "SetUnhandledExceptionFilter", set_unhandled_exception_filter),
    api!(Kernel32, "UnhandledExceptionFilter", unhandled_exception_filter),
    api!(Kernel32, "AddVectoredExceptionHandler", add_vectored_exception_handler),
    api!(Kernel32, "RemoveVectoredExceptionHandler", remove_vectored_exception_handler),
    api!(Kernel32, "AddVectoredContinueHandler", add_vectored_continue_handler),
    api!(Kernel32, "RemoveVectoredContinueHandler", remove_vectored_continue_handler),
];

/// EXCEPTION_EXECUTE_HANDLER。
const EXECUTE_HANDLER: u32 = 1;
/// EXCEPTION_CONTINUE_EXECUTION (-1)。
const CONTINUE_EXECUTION: u32 = 0xFFFF_FFFF;

/// 関数を置き、前の関数を返す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 前に置いた関数 (初めは NULL) を返し、`filter` を覚える。最後のエラーは変えない @test(sake::guests modules::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn set_unhandled_exception_filter(ctx: &mut Ctx<'_, '_, Kernel32>, (filter,): (u32,)) -> Result<Reply, End> {
    let previous = core::mem::replace(&mut ctx.dll_mut().top_filter, filter);
    Ok(Reply::Return(previous))
}

/// 置いてある未処理の例外の関数を EXCEPTION_POINTERS で呼び、[`unhandled`] を答える (Windows 実機 guest/uef.golden)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 置いた関数があれば、その関数を `pointers` で呼んで [`unhandled`] の答え。無ければ EXCEPTION_EXECUTE_HANDLER。最後のエラーは変えない @test(sake::guests uef::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn unhandled_exception_filter(ctx: &mut Ctx<'_, '_, Kernel32>, (pointers,): (u32,)) -> Result<Reply, End> {
    let filter = ctx.dll().top_filter;
    if filter == 0 {
        return Ok(Reply::Return(EXECUTE_HANDLER));
    }
    Ok(Reply::Call(Callback { target: filter, args: vec![Arg::Value(pointers)], then: Then::Unhandled }))
}

/// 未処理の例外の関数の答え `value` への UnhandledExceptionFilter の答え。
///
/// # 契約
/// - 後: EXCEPTION_CONTINUE_EXECUTION (-1) はそのまま、他の値は全て EXCEPTION_EXECUTE_HANDLER (0・2・-2 も。guest/uef.golden の search・two・minus_two) @test(sake::guests uef::the_default_host_matches_windows) @kani(unhandled_filter_answer)
///
/// 篩型で絞らない: 答えはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(in crate::win) const fn unhandled(value: u32) -> u32 {
    match value {
        CONTINUE_EXECUTION => CONTINUE_EXECUTION,
        _ => EXECUTE_HANDLER,
    }
}

/// 例外のハンドラの一覧へ `handler` を足す。
///
/// # 契約
/// - 拒む: 登録の番号が尽きれば `End`
/// - 後: `first` が 0 なら末尾、他は先頭へ足し、番号 (0 でない) を返す。最後のエラーは変えない @test(sake::guests vectored::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn add_vectored_exception_handler(ctx: &mut Ctx<'_, '_, Kernel32>, (first, handler): (u32, u32)) -> Result<Reply, End> {
    add(ctx, List::Exceptions, first, handler)
}

/// 例外のハンドラの一覧から番号 `number` の登録を外す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 一覧にあれば外して TRUE、無ければ (NULL、外した番号、他の一覧の番号) FALSE。最後のエラーは変えない @test(sake::guests vectored::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn remove_vectored_exception_handler(ctx: &mut Ctx<'_, '_, Kernel32>, (number,): (u32,)) -> Result<Reply, End> {
    Ok(remove(ctx, List::Exceptions, number))
}

/// 続ける時のハンドラの一覧へ `handler` を足す。
///
/// # 契約
/// - 拒む: 登録の番号が尽きれば `End`
/// - 後: `first` が 0 なら末尾、他は先頭へ足し、番号 (0 でない) を返す。最後のエラーは変えない @test(sake::guests vectored::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn add_vectored_continue_handler(ctx: &mut Ctx<'_, '_, Kernel32>, (first, handler): (u32, u32)) -> Result<Reply, End> {
    add(ctx, List::Continues, first, handler)
}

/// 続ける時のハンドラの一覧から番号 `number` の登録を外す。
///
/// # 契約
/// - 拒む: なし
/// - 後: 一覧にあれば外して TRUE、無ければ (NULL、外した番号、他の一覧の番号) FALSE。最後のエラーは変えない @test(sake::guests vectored::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn remove_vectored_continue_handler(ctx: &mut Ctx<'_, '_, Kernel32>, (number,): (u32,)) -> Result<Reply, End> {
    Ok(remove(ctx, List::Continues, number))
}

/// 一覧 `list` へ `handler` を足し、番号を返す。
///
/// # 契約
/// - 拒む: 登録の番号が尽きれば `End`
/// - 後: `first` が 0 なら末尾、他は先頭へ足し、番号 (0 でない) を返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, List, u32, u32) -> Result<Reply, End>)]
fn add(ctx: &mut Ctx<'_, '_, Kernel32>, list: List, first: u32, handler: u32) -> Result<Reply, End> {
    let place = if first == 0 { Place::Last } else { Place::First };
    let number = ctx.dll_mut().vectored.add(list, place, handler).ok_or(state("ベクタ化されたハンドラの番号が尽きた"))?;
    Ok(Reply::Return(number))
}

/// 一覧 `list` から番号 `number` の登録を外す。
///
/// # 契約
/// - 後: 一覧にあれば外して TRUE、無ければ FALSE
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, List, u32) -> Reply)]
fn remove(ctx: &mut Ctx<'_, '_, Kernel32>, list: List, number: u32) -> Reply {
    Reply::Return(if ctx.dll_mut().vectored.remove(list, number) { TRUE } else { FALSE })
}
