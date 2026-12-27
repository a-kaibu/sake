//! コンソールの制御の知らせ (kernel32 の `SetConsoleCtrlHandler`)。
//!
//! 登録した関数の並びと、Ctrl+C を無視する印をプロセスが持つ。同じ関数を重ねて登録でき、外すときは
//! 後から登録したものを一つ外す。登録していない関数は外せない (ERROR_INVALID_PARAMETER)。sake は
//! コンソールの出来事 (Ctrl+C・Ctrl+Break・閉じること) を起こさないので、登録した関数は呼ばれない
//! (guest/signal.golden)。
//!
//! コンソールのサブシステムのプログラムはコンソールを持ち、入力と出力のコードページは地域の設定の OEM コードページで
//! 始まる (guest/concode.golden)。親がコンソールを持てば、子は同じコンソールを使うので、変えたコードページは互いに見える
//! (guest/conshare.golden)。GUI のプログラムはコンソールを持たず、コードページを聞くと 0 (guest/nocon.golden)。

use sake_kernel32_core::console::{ConsolePages, Handler, Side};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{Bool32, CodePageNumber};
use sake::win::cases::Kernel32Case;
use sake::win::error::WinError;
use sake::win::Reply;
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::codepage::valid::measured_validity;

/// コンソールの制御の関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "SetConsoleCtrlHandler", set_console_ctrl_handler),
    api!(Kernel32, "GetConsoleCP", get_console_cp),
    api!(Kernel32, "GetConsoleOutputCP", portable get_console_output_cp),
    api!(Kernel32, "SetConsoleCP", set_console_cp),
    api!(Kernel32, "SetConsoleOutputCP", set_console_output_cp),
    api!(Kernel32, "GetOEMCP", portable get_oem_cp),
];

/// `IsValidCodePage` の測った番号の他の、コンソールが使えないと測った番号 (guest/conpages.golden)。
const REFUSED_PAGES: [u32; 5] = [42, 12000, 99999, 0x101F4, u32::MAX];

/// コンソールがコードページ `page` を使えるか。
///
/// # 契約
/// - 拒む: Windows で測っていない番号なら `None`
/// - 後: `IsValidCodePage` の測った答えと同じで、[`REFUSED_PAGES`] は偽 @kani(console_page_validity) @test(sake::guests conpages::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn usable(page: u32) -> Option<bool> {
    if REFUSED_PAGES.contains(&page) { Some(false) } else { measured_validity(page) }
}

/// 関数を登録するか外す。関数が NULL なら、Ctrl+C を無視する印を立てるか下ろす。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: NULL なら印を `add` にして TRUE。登録は TRUE。登録していない関数を外せば FALSE と ERROR_INVALID_PARAMETER。成功は最後のエラーを変えない @test(sake::guests signal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32)) -> Result<Reply, End>)]
fn set_console_ctrl_handler(ctx: &mut Ctx<'_, '_, Kernel32>, (handler, add): (Va, Bool32)) -> Result<Reply, End> {
    let add = add.0 != 0;
    if handler.get() == 0 {
        ctx.dll_mut().console.ignore_ctrl_c(add);
        return Ok(Reply::Return(TRUE));
    }
    if ctx.dll_mut().console.set(Handler(handler.get()), add) {
        return Ok(Reply::Return(TRUE));
    }
    ctx.fail(WinError::INVALID_PARAMETER, FALSE)
}

/// 呼んだプロセスのコンソールのコードページ。
fn attached_pages<'c>(ctx: &'c mut Ctx<'_, '_, Kernel32>) -> Option<&'c mut ConsolePages> {
    let kernel32 = ctx.dll_mut();
    kernel32.console.pages(&mut kernel32.consoles)
}

/// コンソールの `side` のコードページを返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあればコードページ (最後のエラーは変えない)。無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Side) -> Result<Reply, End>)]
fn answer_page(ctx: &mut Ctx<'_, '_, Kernel32>, side: Side) -> Result<Reply, End> {
    match attached_pages(ctx) {
        Some(pages) => Ok(Reply::Return(pages.page(side))),
        None => ctx.fail(WinError::INVALID_HANDLE, 0),
    }
}

/// `SetConsoleOutputCP` の成功が残す最後のエラー (ERROR_SEM_NOT_FOUND、guest/conpages.golden)。
const OUTPUT_LEAVES: WinError = WinError::SEM_NOT_FOUND;

/// コンソールの `side` のコードページを変える関数 `api` の返事。
///
/// # 契約
/// - 拒む: コンソールがあって、使えるかを測っていない番号なら `Unsupported`。最後のエラーを書けなければ `End`
/// - 後: コンソールが無ければ番号に依らず ERROR_INVALID_HANDLE、使えない番号は ERROR_INVALID_PARAMETER で、どちらも FALSE で何も変えない。他は `side` だけを `page` にして TRUE で、入力は最後のエラーを変えず、出力は [`OUTPUT_LEAVES`] にする @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Side, u32) -> Result<Reply, End>)]
fn set_page(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, side: Side, page: u32) -> Result<Reply, End> {
    let Some(pages) = attached_pages(ctx) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    match usable(page) {
        None => return Err(unsupported(api, Kernel32Case::UnmeasuredCodePage)),
        Some(false) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Some(true) => pages.set(side, page),
    }
    match side {
        Side::Input => {}
        Side::Output => ctx.set_last_error(OUTPUT_LEAVES)?,
    }
    Ok(Reply::Return(TRUE))
}

/// コンソールの入力のコードページを変える。
///
/// # 契約
/// - 拒む: [`set_page`] の拒むもの
/// - 後: 入力の [`set_page`] の返事 @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CodePageNumber,)) -> Result<Reply, End>)]
fn set_console_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (page,): (CodePageNumber,)) -> Result<Reply, End> {
    set_page(ctx, "SetConsoleCP", Side::Input, page.0)
}

/// コンソールの出力のコードページを変える。
///
/// # 契約
/// - 拒む: [`set_page`] の拒むもの
/// - 後: 出力の [`set_page`] の返事 @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CodePageNumber,)) -> Result<Reply, End>)]
fn set_console_output_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (page,): (CodePageNumber,)) -> Result<Reply, End> {
    set_page(ctx, "SetConsoleOutputCP", Side::Output, page.0)
}

/// コンソールの入力のコードページ。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあれば入力のコードページ、無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_console_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    answer_page(ctx, Side::Input)
}

/// コンソールの出力のコードページ。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあれば出力のコードページ、無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_console_output_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    answer_page(ctx, Side::Output)
}

/// 既定の OEM コードページ。
///
/// # 契約
/// - 拒む: なし
/// - 後: 実行の設定の地域の OEM コードページ (932 か 437) @test(sake::guests concode::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn get_oem_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.core().code_page.oem()))
}

#[cfg(kani)]
mod proofs;
