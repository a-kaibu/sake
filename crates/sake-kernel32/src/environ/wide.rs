//! 環境変数の値を UTF-16 で読み書きし展開する関数 (kernel32 の `ExpandEnvironmentStringsW`・`GetEnvironmentVariableW`・
//! `SetEnvironmentVariableW`)。
//!
//! Windows 実機 (guest/wideenv.golden の env.*) で測った規則は `GetEnvironmentVariableA` と同じで、大きさと長さを単位で
//! 数える。足りない入れ物の先頭に 0 を書くところだけが違う (ANSI の関数は何も書かない)。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::environ::whole_before;
use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, abi, access_violation, state};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::DataLength;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::environ::expand::substituted;
use crate::environ::{MAX_TEXT, bad_name};
use sake::win::kernel32::environ::Text;

/// UTF-16 で環境を読む関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "ExpandEnvironmentStringsW", portable expand_environment_strings_w),
    api!(Kernel32, "GetEnvironmentVariableW", portable get_environment_variable_w),
    api!(Kernel32, "SetEnvironmentVariableW", portable set_environment_variable_w),
];

/// 変数の名前を UTF-16 で読む。読めなければ例外の答え、長すぎれば `api` の `Unsupported`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va) -> Result<Result<Vec<u16>, Reply>, End>)]
fn read_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: Va) -> Result<Result<Vec<u16>, Reply>, End> {
    let at = ctx.at();
    Ok(match abi::read_wide(ctx.process(), ctx.env(), name, MAX_TEXT.saturating_add(1)).or_fault()? {
        Ok(Some(name)) => Ok(name.into_units()),
        Ok(None) => return Err(unsupported(api, Kernel32Case::NameOver32767Chars)),
        Err(fault) => Err(Reply::Raise(access_violation(at.eip, fault))),
    })
}

/// 入れ物へ書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Written {
    /// 値と終わりの 0。
    Value,
    /// 終わりの 0 だけ。
    Empty,
    /// 何も書かない (大きさ 0)。
    Nothing,
}

/// 終わりの 0 を含めて `whole` 単位の値を、大きさ `size` 単位の入れ物へ読むときに書くものと、返す値。
///
/// # 契約
/// - 後: 収まれば値と `whole - 1`、収まらなければ終わりの 0 だけ (大きさ 0 なら何も書かない) と `whole` @kani(environ_wide_answer) @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
const fn answer(whole: u32, size: u32) -> (Written, u32) {
    match size {
        0 => (Written::Nothing, whole),
        _ if whole <= size => (Written::Value, whole.saturating_sub(1)),
        _ => (Written::Empty, whole),
    }
}

/// # 契約
/// - 拒む: 名前が長すぎる、または値を UTF-16 にできなければ `End`。名前を読めないか書けなければ例外
/// - 後: 無い変数は ENVVAR_NOT_FOUND で 0。収まらなければ先頭に 0 だけを書いて (大きさ 0 なら書かない) 0 を含めた要る単位の数。収まれば 0 で終えて書き、長さを返す。変数があれば最後のエラーは変えない @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_environment_variable_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, buffer, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetEnvironmentVariableW";
    let name = match read_name_w(ctx, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let code_page = ctx.core().code_page;
    let Some(found) = ctx.dll().environment.find(&name, code_page)? else {
        return ctx.fail(WinError::ENVVAR_NOT_FOUND, 0);
    };
    let bytes = sake::guest::le_bytes(&[found.value.units.as_slice(), &[0]].concat());
    let whole = u32::try_from(bytes.as_chunks::<2>().0.len()).map_err(|_| state("値の長さ"))?;
    let (written, returned) = answer(whole, size.0);
    let text = match written {
        Written::Value => bytes.as_slice(),
        Written::Empty => &[0, 0],
        Written::Nothing => return Ok(Reply::Return(returned)),
    };
    Ok(Reply::after(ctx.write_or_raise(buffer, text)?, Reply::Return(returned)))
}

/// 空の名前か先頭の後に = のある名前は INVALID_PARAMETER。値の指し先が 0 なら消す。そうでなければ値を入れる (長さは限らない)。
/// 読めなければ例外。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn set_environment_variable_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, value): (Va, Va)) -> Result<Reply, End> {
    const API: &str = "SetEnvironmentVariableW";
    let at = ctx.at();
    let name = match read_name_w(ctx, API, name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    if bad_name(&name, u16::from(b'=')) {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let value = if value.get() == 0 {
        None
    } else {
        match abi::read_wide(ctx.process(), ctx.env(), value, usize::MAX).or_fault()? {
            Ok(Some(value)) => Some(value.into_units()),
            Ok(None) => return Err(state("終わりの 0 まで読んだ値が無い")),
            Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
        }
    };
    let code_page = ctx.core().code_page;
    let text = |units| Text::from_units(units, code_page).ok_or_else(|| unsupported(API, Kernel32Case::ValueNotAnsi));
    let name = text(name)?;
    let value = value.map(text).transpose()?;
    ctx.dll_mut().environment.set(name, value, code_page)?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`substituted`] の拒む文字、長すぎる元の文字は `Unsupported`。読めないか書けなければ例外。そのまま残した % のある文字が収まらなければ `Unsupported`
/// - 後: 0 を含めた展開の単位の数を返し、収まれば全てを書き、収まらなければ [`whole_before`] までと終わりの 0 を書く。最後のエラーは変えない @test(sake::guests x64expand::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn expand_environment_strings_w(ctx: &mut Ctx<'_, '_, Kernel32>, (source, dest, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "ExpandEnvironmentStringsW";
    let source = match read_name_w(ctx, API, source)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let code_page = ctx.core().code_page;
    let environment = &ctx.dll().environment;
    let expanded = substituted(&source, |name| Ok(environment.find(name, code_page)?.map(|found| found.value.units)))?.map_err(|case| unsupported(API, case))?;
    let text = expanded.text.as_slice();
    let bytes = sake::guest::le_bytes(&[text, &[0]].concat());
    let needed = u32::try_from(bytes.as_chunks::<2>().0.len()).map_err(|_| state("値の長さ"))?;
    if size.0 == 0 {
        return Ok(Reply::Return(needed));
    }
    // そのまま残した % のある文字が収まらないときの書き方は、実機で終わりの 0 が無い例があり、規則が分かっていない。
    if expanded.kept && sake_num::host_len(size.0) <= text.len() {
        return Err(unsupported(API, Kernel32Case::ExpandTruncatedKeptName));
    }
    // 収まらなければ、入るだけの単位と終わりの 0 を書く (変数の値は全体が入らなければ書かない)。
    let room = sake_num::host_len(size.0).saturating_sub(1).min(text.len());
    let fits = text.get(..whole_before(room, &expanded.values)).ok_or(state("展開した文字の切れ目"))?;
    let written = sake::guest::le_bytes(&[fits, &[0]].concat());
    Ok(Reply::after(ctx.write_or_raise(dest, &written)?, Reply::Return(needed)))
}
