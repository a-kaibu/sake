//! kernel.appcore のアプリの種類ごとの方針 (`AppPolicyGetThreadInitializationType`・`AppPolicyGetProcessTerminationMethod`)。
//!
//! Windows 実機 (guest/crtthread.golden) で測った: デスクトップのアプリの方針はどちらも 0 (AppPolicyThreadInitializationType_None・
//! AppPolicyProcessTerminationMethod_ExitProcess)。今のプロセスのトークン (-4) と実効のトークン (-6) は方針を書いて
//! ERROR_SUCCESS、今のスレッドのトークン (-5) は偽装していないので方針に 0 を書いて STATUS_NO_TOKEN の HRESULT、NULL は何も書かずに
//! ERROR_INVALID_PARAMETER。答えは戻り値だけで、最後のエラーは変えない。

use sake_winapi::args::Handle;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

sake_core::cases! {
    /// kernel.appcore の、扱わない使い方。
    AppcoreCase {
        OpenedToken = "NULL と疑似トークン (-4・-5・-6) の他のトークン",
    }
}

/// ERROR_SUCCESS。
const SUCCESS: u32 = 0;
/// ERROR_INVALID_PARAMETER。
const INVALID_PARAMETER: u32 = 87;
/// HRESULT_FROM_NT(STATUS_NO_TOKEN)。
const NO_TOKEN: u32 = 0xD000_007C;
/// デスクトップのアプリの、スレッドの初期化とプロセスの終了の方針の値。
const DESKTOP: u32 = 0;
/// AppPolicyWindowingModel_ClassicDesktop。
const CLASSIC_DESKTOP: u32 = 2;
/// AppPolicyShowDeveloperDiagnostic_ShowUI。
const SHOW_UI: u32 = 1;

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
/// - 後: プロセスと実効のトークンは `own` と ERROR_SUCCESS、スレッドのトークンは方針 0 と STATUS_NO_TOKEN の HRESULT、NULL は書かずに ERROR_INVALID_PARAMETER @kani(policy_answers_by_token)
const fn answer(token: Token, own: u32) -> Result<(Option<u32>, u32), AppcoreCase> {
    match token {
        Token::Null => Ok((None, INVALID_PARAMETER)),
        Token::Own => Ok((Some(own), SUCCESS)),
        Token::Thread => Ok((Some(0), NO_TOKEN)),
        Token::Opened => Err(AppcoreCase::OpenedToken),
    }
}

/// UCRT が `_beginthreadex` の COM の初期化と、終了の仕方を聞く二つの関数。どちらの方針も 0 なので、同じ処理。
///
/// # 契約
/// - 拒む: 開いたトークンは `Refused`、書けない出力先は access violation
/// - 後: [`answer`] の値を `policy` に書いて戻り値を返す @test(sake::guests crtthread::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn app_policy(guest: Guest<'_>, args: (Handle, Va)) -> Result<Answer, Halt> {
    asked(guest, args, DESKTOP)
}

/// `AppPolicyGetWindowingModel(トークン, 方針)`。
///
/// # 契約
/// - 拒む: [`app_policy`] と同じ
/// - 後: デスクトップのアプリは 2 (ClassicDesktop) @test(sake::guests region::the_default_host_matches_windows) @test(sake::guests x64sidedlls::the_default_host_matches_windows)
///
/// # Errors
///
/// [`app_policy`] と同じ。
pub fn windowing_model(guest: Guest<'_>, args: (Handle, Va)) -> Result<Answer, Halt> {
    asked(guest, args, CLASSIC_DESKTOP)
}

/// `AppPolicyGetShowDeveloperDiagnostic(トークン, 方針)`。
///
/// # 契約
/// - 拒む: [`app_policy`] と同じ
/// - 後: デスクトップのアプリは 1 (ShowUI) @test(sake::guests region::the_default_host_matches_windows) @test(sake::guests x64sidedlls::the_default_host_matches_windows)
///
/// # Errors
///
/// [`app_policy`] と同じ。
pub fn developer_diagnostic(guest: Guest<'_>, args: (Handle, Va)) -> Result<Answer, Halt> {
    asked(guest, args, SHOW_UI)
}

/// 方針の値 `own` を聞くトークンに応じて書く。
fn asked(mut guest: Guest<'_>, (handle, policy): (Handle, Va), own: u32) -> Result<Answer, Halt> {
    let (value, returned) = answer(token(handle.0), own).map_err(|case| Halt::Refused(case.into()))?;
    if let Some(value) = value {
        guest.write(policy, &value.to_le_bytes())?;
    }
    Ok(Answer::new(returned))
}
