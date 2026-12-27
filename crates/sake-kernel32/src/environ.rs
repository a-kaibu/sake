//! 環境変数 (kernel32 の `GetEnvironmentVariableA`・`SetEnvironmentVariableA`・`GetEnvironmentStringsA`・
//! `GetEnvironmentStrings`・`FreeEnvironmentStringsA`・`GetEnvironmentStringsW`・`FreeEnvironmentStringsW`)。
//!
//! 環境はプロセスが持つ「名前=値」の並びで、初めは空。名前は大文字と小文字を区別せずに比べ、並びは
//! Windows と同じく名前の大文字にした順に保つ。`GetEnvironmentStringsA` は呼ぶたびに今の並びの写しを
//! 新しい領域に置き (各項目を 0 で終え、最後にもう一つ 0)、`FreeEnvironmentStringsA` がそれを返す
//! (guest/environ.golden)。`GetEnvironmentStringsW` は同じ並びを既定の ANSI コードページから UTF-16 にした写しを
//! 置く (guest/envw.golden)。

use sake::end::End;
use sake::guest::{PageLen, Va};
use sake::win::{Reply, abi, state};
use sake::win::abi::Guest as _;
use sake::win::api::{Api, TRUE, Widths, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::environ::{Form, Placed};
use sake::win::step::Guest;
use sake_kernel32_core::environ::calls::{
    Variables, expand_environment_strings_a, expand_environment_strings_w, get_environment_variable_a, get_environment_variable_w, set_environment_variable_a,
    set_environment_variable_w,
};

/// 環境変数の関数。
pub static APIS: [Api; 11] = [
    // 32 ビットだけの行は、x64 のゲストで実機の記録を取っていない。
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetEnvironmentVariableA", pure(variables) get_environment_variable_a) },
    api!(Kernel32, "SetEnvironmentVariableA", pure(variables) set_environment_variable_a),
    api!(Kernel32, "GetEnvironmentVariableW", pure(variables) get_environment_variable_w),
    api!(Kernel32, "SetEnvironmentVariableW", pure(variables) set_environment_variable_w),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "ExpandEnvironmentStringsA", pure(variables) expand_environment_strings_a) },
    api!(Kernel32, "ExpandEnvironmentStringsW", pure(variables) expand_environment_strings_w),
    api!(Kernel32, "GetEnvironmentStringsA", portable get_environment_strings_a),
    // kernel32 は接尾辞の無い名前も ANSI の写しとして出す (guest/environ.golden の plain.*)。
    api!(Kernel32, "GetEnvironmentStrings", get_environment_strings_a),
    api!(Kernel32, "FreeEnvironmentStringsA", portable free_environment_strings_a),
    api!(Kernel32, "GetEnvironmentStringsW", portable get_environment_strings_w),
    api!(Kernel32, "FreeEnvironmentStringsW", portable free_environment_strings_w),
];

/// 環境変数を読み書きする関数の借りる状態。
fn variables<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Variables<'a> {
    let (process, code_page) = (ctx.process(), ctx.core().code_page);
    let (kernel32, _, _, env) = ctx.layers();
    Variables { environment: &mut kernel32.environment, code_page, guest: Guest::new(env, process) }
}

/// 写しの文字の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    /// ANSI (`GetEnvironmentStringsA`)。
    Narrow,
    /// UTF-16 (`GetEnvironmentStringsW`)。
    Wide,
}

/// 環境の写しを新しい区画に置いて番地を返す。
///
/// # 契約
/// - 拒む: 長さを表せない、または写しを書けなければ `End`
/// - 後: 全ての変数を `名前=値` の 0 で終わる並びにし、空の並びで終えた写し (`width` の文字) を新しい区画に置いて番地を返す。区画を取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests environ::the_default_host_matches_windows) @test(sake::guests envw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 区画を確定した後で書けずに止まる
fn copy_out(ctx: &mut Ctx<'_, '_, Kernel32>, width: Width) -> Result<Reply, End> {
    let code_page = ctx.core().code_page;
    let block = match width {
        Width::Narrow => ctx.dll().environment.block(code_page).map_err(state)?,
        Width::Wide => sake::guest::le_bytes(&ctx.dll().environment.wide_block(code_page).map_err(state)?),
    };
    let len = u32::try_from(block.len()).ok().and_then(PageLen::granules).ok_or(state("環境の長さ"))?;
    let Ok(base) = needs::allocate(ctx, len, sake::win::kernel32::vm::Origin::Environment)? else {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
    };
    abi::write_bytes(ctx.process(), ctx.env(), base, &block).or_fault()?.map_err(|_| state("環境の写しを書けない"))?;
    ctx.dll_mut().environment.placed(form(width), Placed { base: base.get(), len: len.get() });
    Ok(Reply::Return(base.get()))
}

/// 全ての変数を `名前=値` の 0 で終わる並びにし、空の並びで終えた写しを新しい区画に置いて番地を返す。区画を取れなければ NOT_ENOUGH_MEMORY で 0。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_environment_strings_a(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    copy_out(ctx, Width::Narrow)
}

/// # 契約
/// - 拒む: 長さを表せない、または写しを書けなければ `End`
/// - 後: GetEnvironmentStringsA と同じ並びの UTF-16 の写しを新しい区画に置いて番地を返す。区画を取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests envw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 区画を確定した後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_environment_strings_w(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    copy_out(ctx, Width::Wide)
}

/// 写しの形。
const fn form(width: Width) -> Form {
    match width {
        Width::Narrow => Form::Narrow,
        Width::Wide => Form::Wide,
    }
}

/// 写しを返す。
///
/// # 契約
/// - 拒む: `width` の写しを返す関数が返していなければ `End` (呼ぶ側が確かめてある内部の不変条件の違反)、外せなければ `End`
/// - 後: 写しの区画を外して TRUE @test(sake::guests environ::the_default_host_matches_windows) @test(sake::guests envw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 覚えを消した後で外せずに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Width) -> Result<Reply, End>)]
fn free_block(ctx: &mut Ctx<'_, '_, Kernel32>, block: u32, width: Width) -> Result<Reply, End> {
    if !ctx.dll_mut().environment.freed(form(width), block) {
        return Err(sake::win::state("返していない環境の写し"));
    }
    needs::release(ctx, Va::new(block))?;
    Ok(Reply::Return(TRUE))
}

/// 写しの区画を外して TRUE。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn free_environment_strings_a(ctx: &mut Ctx<'_, '_, Kernel32>, (block,): (Va,)) -> Result<Reply, End> {
    if !ctx.dll().environment.holds(Form::Narrow, block.get()) {
        return Err(unsupported("FreeEnvironmentStringsA", Kernel32Case::NotEnvironmentStringsA));
    }
    free_block(ctx, block.get(), Width::Narrow)
}

/// # 契約
/// - 拒む: GetEnvironmentStringsW の返していない指し先、または外せなければ `End`
/// - 後: 写しの区画を外して TRUE @test(sake::guests envw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 覚えを消した後で外せずに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn free_environment_strings_w(ctx: &mut Ctx<'_, '_, Kernel32>, (block,): (Va,)) -> Result<Reply, End> {
    if !ctx.dll().environment.holds(Form::Wide, block.get()) {
        return Err(unsupported("FreeEnvironmentStringsW", Kernel32Case::NotEnvironmentStringsW));
    }
    free_block(ctx, block.get(), Width::Wide)
}
