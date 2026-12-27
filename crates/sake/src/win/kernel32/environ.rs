//! 環境変数 (kernel32 の `GetEnvironmentVariableA`・`SetEnvironmentVariableA`・`GetEnvironmentStringsA`・
//! `GetEnvironmentStrings`・`FreeEnvironmentStringsA`・`GetEnvironmentStringsW`・`FreeEnvironmentStringsW`)。
//!
//! 環境はプロセスが持つ「名前=値」の並びで、初めは空。名前は大文字と小文字を区別せずに比べ、並びは
//! Windows と同じく名前の大文字にした順に保つ。`GetEnvironmentStringsA` は呼ぶたびに今の並びの写しを
//! 新しい領域に置き (各項目を 0 で終え、最後にもう一つ 0)、`FreeEnvironmentStringsA` がそれを返す
//! (guest/environ.golden)。`GetEnvironmentStringsW` は同じ並びを既定の ANSI コードページから UTF-16 にした写しを
//! 置く (guest/envw.golden)。

use crate::win::args::DataLength;
use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};

use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Reply, access_violation, state};
use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

pub(in crate::win) mod expand;
mod store;
pub(super) mod wide;

pub(in crate::win) use store::Environment;
use store::Text;

/// 環境変数の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "GetEnvironmentVariableA", get_environment_variable_a),
    api!(Kernel32, "SetEnvironmentVariableA", portable set_environment_variable_a),
    api!(Kernel32, "GetEnvironmentStringsA", get_environment_strings_a),
    // kernel32 は接尾辞の無い名前も ANSI の写しとして出す (guest/environ.golden の plain.*)。
    api!(Kernel32, "GetEnvironmentStrings", get_environment_strings_a),
    api!(Kernel32, "FreeEnvironmentStringsA", portable free_environment_strings_a),
    api!(Kernel32, "GetEnvironmentStringsW", portable get_environment_strings_w),
    api!(Kernel32, "FreeEnvironmentStringsW", portable free_environment_strings_w),
];

/// 名前と値の長さの上限 (Windows の環境変数の上限、0 を含まない)。
const MAX_TEXT: usize = 32_767;

/// 写しの文字の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    /// ANSI (`GetEnvironmentStringsA`)。
    Narrow,
    /// UTF-16 (`GetEnvironmentStringsW`)。
    Wide,
}

/// `addr` の 0 で終わる文字。読めなければ例外、長すぎれば `None`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<Option<Vec<u8>>, Reply>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<Option<Vec<u8>>, Reply>, End> {
    let at = ctx.at();
    match abi::read_c_string(ctx.process(), ctx.env(), Va::new(addr), MAX_TEXT.saturating_add(1)).or_fault()? {
        Ok(text) => Ok(Ok(text)),
        Err(fault) => Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    }
}

/// 変数の名前を読む。読めなければ例外の答え、長すぎれば `api` の `Unsupported`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va) -> Result<Result<Vec<u8>, Reply>, End>)]
fn read_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: Va) -> Result<Result<Vec<u8>, Reply>, End> {
    Ok(match read_text(ctx, name.get())? {
        Ok(Some(name)) => Ok(name),
        Ok(None) => return Err(unsupported(api, Kernel32Case::NameOver32767Chars)),
        Err(reply) => Err(reply),
    })
}

/// 無い変数は ENVVAR_NOT_FOUND で 0、値が 32767 バイト以上なら NOT_ENOUGH_MEMORY で 0。収まらなければ何も書かず 0 を含めた要る大きさ。
/// 収まれば 0 で終えて書き長さを返す。読み書きできなければ例外。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_environment_variable_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, buffer, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetEnvironmentVariableA";
    let at = ctx.at();
    let name = match read_name(ctx, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let code_page = ctx.core().code_page;
    let name = Text::from_bytes(name, code_page)?;
    let Some(found) = ctx.dll().environment.find(&name.units, code_page)? else {
        return ctx.fail(WinError::ENVVAR_NOT_FOUND, 0);
    };
    let value = found.value.bytes;
    if value.len() >= MAX_TEXT {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
    }
    let length = u32::try_from(value.len()).map_err(|_| state("値の長さ"))?;
    if length >= size.0 {
        // 収まらなければ、0 を含めた要る大きさを返し、何も書かない。
        return Ok(Reply::Return(length.saturating_add(1)));
    }
    let process = ctx.process();
    if let Err(reply) = abi::write_c_string(process, ctx.env(), buffer, &value).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(length))
}

/// 空の名前か先頭の後に = のある名前か。先頭の = は "=C:" などの隠れた変数の名前。
fn bad_name<T: PartialEq + Copy>(name: &[T], equals: T) -> bool {
    name.is_empty() || name.iter().skip(1).any(|&unit| unit == equals)
}

/// 空の名前か先頭の後に = のある名前、32766 バイトを超える値は INVALID_PARAMETER。値の指し先が 0 なら消す。そうでなければ値を入れる
/// (既にある変数は元の綴りを保つ)。読めなければ例外。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn set_environment_variable_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, value): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "SetEnvironmentVariableA";
    let name = match read_name(ctx, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    if bad_name(&name, b'=') {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let value = if value.get() == 0 {
        None
    } else {
        match read_text(ctx, value.get())? {
            Ok(Some(value)) if value.len() < MAX_TEXT => Some(value),
            Ok(_) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
            Err(reply) => return Ok(reply),
        }
    };
    let code_page = ctx.core().code_page;
    let name = Text::from_bytes(name, code_page)?;
    let value = value.map(|value| Text::from_bytes(value, code_page)).transpose()?;
    ctx.dll_mut().environment.set(name, value, code_page)?;
    Ok(Reply::Return(TRUE))
}

/// 環境の写しを新しい区画に置いて番地を返す。
///
/// # 契約
/// - 拒む: 長さを表せない、または写しを書けなければ `End`
/// - 後: 全ての変数を `名前=値` の 0 で終わる並びにし、空の並びで終えた写し (`width` の文字) を新しい区画に置いて番地を返す。区画を取れなければ NOT_ENOUGH_MEMORY で 0 @test(sake::guests environ::the_default_host_matches_windows) @test(sake::guests envw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を確定した後で書けずに止まる
fn copy_out(ctx: &mut Ctx<'_, '_, Kernel32>, width: Width) -> Result<Reply, End> {
    let code_page = ctx.core().code_page;
    let block = match width {
        Width::Narrow => ctx.dll().environment.block(code_page)?,
        Width::Wide => crate::guest::le_bytes(&ctx.dll().environment.wide_block(code_page)?),
    };
    let len = u32::try_from(block.len()).ok().and_then(PageLen::granules).ok_or(state("環境の長さ"))?;
    let Ok(base) = needs::allocate(ctx, len, crate::win::kernel32::vm::Origin::Environment)? else {
        return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
    };
    abi::write_bytes(ctx.process(), ctx.env(), base, &block).or_fault()?.map_err(|_| state("環境の写しを書けない"))?;
    let blocks = match width {
        Width::Narrow => &mut ctx.dll_mut().environment.blocks,
        Width::Wide => &mut ctx.dll_mut().environment.wide_blocks,
    };
    blocks.insert(base.get(), len.get());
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を確定した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_environment_strings_w(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    copy_out(ctx, Width::Wide)
}

/// 写しを返す。
///
/// # 契約
/// - 拒む: `width` の写しを返す関数が返していなければ `End` (呼ぶ側が確かめてある内部の不変条件の違反)、外せなければ `End`
/// - 後: 写しの区画を外して TRUE @test(sake::guests environ::the_default_host_matches_windows) @test(sake::guests envw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えを消した後で外せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, Width) -> Result<Reply, End>)]
fn free_block(ctx: &mut Ctx<'_, '_, Kernel32>, block: u32, width: Width) -> Result<Reply, End> {
    let blocks = match width {
        Width::Narrow => &mut ctx.dll_mut().environment.blocks,
        Width::Wide => &mut ctx.dll_mut().environment.wide_blocks,
    };
    blocks.remove(&block).ok_or(crate::win::state("返していない環境の写し"))?;
    needs::release(ctx, Va::new(block))?;
    Ok(Reply::Return(TRUE))
}

/// 写しの区画を外して TRUE。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn free_environment_strings_a(ctx: &mut Ctx<'_, '_, Kernel32>, (block,): (Va,)) -> Result<Reply, End> {
    if !ctx.dll().environment.blocks.contains_key(&block.get()) {
        return Err(unsupported("FreeEnvironmentStringsA", Kernel32Case::NotEnvironmentStringsA));
    }
    free_block(ctx, block.get(), Width::Narrow)
}

/// # 契約
/// - 拒む: GetEnvironmentStringsW の返していない指し先、または外せなければ `End`
/// - 後: 写しの区画を外して TRUE @test(sake::guests envw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えを消した後で外せずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn free_environment_strings_w(ctx: &mut Ctx<'_, '_, Kernel32>, (block,): (Va,)) -> Result<Reply, End> {
    if !ctx.dll().environment.wide_blocks.contains_key(&block.get()) {
        return Err(unsupported("FreeEnvironmentStringsW", Kernel32Case::NotEnvironmentStringsW));
    }
    free_block(ctx, block.get(), Width::Wide)
}
