//! アプリの種類ごとの振る舞いの方針 (`AppPolicyGetThreadInitializationType`・`AppPolicyGetProcessTerminationMethod`)。
//!
//! Windows 実機 (guest/crtthread.golden) で測った: デスクトップのアプリの方針はどちらも 0 (AppPolicyThreadInitializationType_None・
//! AppPolicyProcessTerminationMethod_ExitProcess)。今のプロセスのトークン (-4) と実効のトークン (-6) は方針を書いて
//! ERROR_SUCCESS、今のスレッドのトークン (-5) は偽装していないので方針に 0 を書いて STATUS_NO_TOKEN の HRESULT、NULL は何も書かずに
//! ERROR_INVALID_PARAMETER。答えは戻り値だけで、最後のエラーは変えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::appcore::Appcore;
use crate::win::cases::AppcoreCase;
use crate::win::ctx::Ctx;

/// 方針の関数。
pub static APIS: [Api; 2] = [
    api!(Appcore, "AppPolicyGetThreadInitializationType", app_policy_get_thread_initialization_type),
    api!(Appcore, "AppPolicyGetProcessTerminationMethod", app_policy_get_process_termination_method),
];

/// ERROR_SUCCESS。
const SUCCESS: u32 = 0;
/// ERROR_INVALID_PARAMETER。
const INVALID_PARAMETER: u32 = 87;
/// HRESULT_FROM_NT(STATUS_NO_TOKEN)。
const NO_TOKEN: u32 = 0xD000_007C;
/// デスクトップのアプリの方針の値 (測った二つの方針のどちらも)。
const DESKTOP: u32 = 0;

/// 方針を聞くトークン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    /// NULL。
    Null,
    /// 今のプロセスのトークン (-4) か、今のスレッドの実効のトークン (-6)。
    Own,
    /// 今のスレッドのトークン (-5)。互換層のスレッドは偽装しないので無い。
    Thread,
    /// 開いたトークンのハンドル。
    Opened,
}

/// トークンの引数の値の意味。
///
/// # 契約
/// - 後: 0 は `Null`、-4 と -6 は `Own`、-5 は `Thread`、他は `Opened` @kani(policy_answers_by_token)
///
/// 篩型で絞らない: ハンドルはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(u32) -> Token)]
const fn token(value: u32) -> Token {
    match value {
        0 => Token::Null,
        0xFFFF_FFFC | 0xFFFF_FFFA => Token::Own,
        0xFFFF_FFFB => Token::Thread,
        _ => Token::Opened,
    }
}

/// 方針を聞く関数の答え: 方針の出力先に書く値 (書かなければ `None`) と戻り値。
///
/// # 契約
/// - 拒む: 開いたトークンは `OpenedToken`
/// - 後: プロセスと実効のトークンは方針と ERROR_SUCCESS、スレッドのトークンは方針 0 と STATUS_NO_TOKEN の HRESULT、NULL は書かずに ERROR_INVALID_PARAMETER @kani(policy_answers_by_token)
///
/// 篩型で絞らない: 決まった値を返すだけで、整数を受け取らない
#[flux_rs::spec(fn(Token) -> Result<(Option<u32>, u32), AppcoreCase>)]
const fn answer(token: Token) -> Result<(Option<u32>, u32), AppcoreCase> {
    match token {
        Token::Null => Ok((None, INVALID_PARAMETER)),
        Token::Own => Ok((Some(DESKTOP), SUCCESS)),
        Token::Thread => Ok((Some(DESKTOP), NO_TOKEN)),
        Token::Opened => Err(AppcoreCase::OpenedToken),
    }
}

/// 二つの関数の共通: トークンの答えを出力先に書いて返す。
///
/// # 契約
/// - 拒む: 開いたトークンは `Unsupported`、kome の失敗なら `End`
/// - 後: [`answer`] の値を `policy` に書いて戻り値を返す。書けなければ access violation @test(sake::guests crtthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先へ書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Appcore>, &str, u32, Va) -> Result<Reply, End>)]
fn get_policy(ctx: &mut Ctx<'_, '_, Appcore>, api: &'static str, handle: u32, policy: Va) -> Result<Reply, End> {
    let (value, returned) = answer(token(handle)).map_err(|case| unsupported(api, case))?;
    if let Some(value) = value
        && let Err(reply) = ctx.write_or_raise(policy, &value.to_le_bytes())?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(returned))
}

/// UCRT の `_beginthreadex` が、スレッドで COM を初期化するかを聞く。
///
/// # 契約
/// - 拒む: [`get_policy`] の拒むもの
/// - 後: 方針は AppPolicyThreadInitializationType_None (0)。答えは [`get_policy`] @test(sake::guests crtthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先へ書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Appcore>, (u32, Va)) -> Result<Reply, End>)]
fn app_policy_get_thread_initialization_type(ctx: &mut Ctx<'_, '_, Appcore>, (handle, policy): (u32, Va)) -> Result<Reply, End> {
    get_policy(ctx, "AppPolicyGetThreadInitializationType", handle, policy)
}

/// UCRT の終了の処理が、プロセスを ExitProcess で終えるかを聞く。
///
/// # 契約
/// - 拒む: [`get_policy`] の拒むもの
/// - 後: 方針は AppPolicyProcessTerminationMethod_ExitProcess (0)。答えは [`get_policy`] @test(sake::guests crtthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先へ書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Appcore>, (u32, Va)) -> Result<Reply, End>)]
fn app_policy_get_process_termination_method(ctx: &mut Ctx<'_, '_, Appcore>, (handle, policy): (u32, Va)) -> Result<Reply, End> {
    get_policy(ctx, "AppPolicyGetProcessTerminationMethod", handle, policy)
}
