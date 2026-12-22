//! 終了を止める理由: ShutdownBlockReasonCreate・ShutdownBlockReasonDestroy。
//!
//! Windows は終了の画面に理由の文字列を出す。sake に終了の画面は無いので、ゲストに見えるのは答えと最後のエラーだけで、
//! それはウィンドウが理由を持つかで決まる (Windows 実機 guest/shutblock.golden、808): 作るのは持っていても TRUE、
//! 除くのは持つときだけ TRUE で、持たなければ FALSE と ERROR_INVALID_PARAMETER。ウィンドウが無ければどちらも FALSE と
//! ERROR_INVALID_WINDOW_HANDLE。TRUE の時は最後のエラーを変えない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::abi::{self, Guest};
use crate::win::error::WinError;
use crate::win::user32::{Hwnd, User};
use crate::win::Reply;

/// 終了を止める理由の関数。
pub static APIS: [Api; 2] = [
    api!(User32, "ShutdownBlockReasonCreate", shutdown_block_reason_create),
    api!(User32, "ShutdownBlockReasonDestroy", shutdown_block_reason_destroy),
];

/// 理由の文字列の長さの上限 (終わりの 0 を含む、MAX_STR_BLOCKREASON)。
const REASON_LIMIT: usize = 256;

/// 理由への操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    /// 作る。
    Create,
    /// 除く。
    Destroy,
}

/// 理由を持つか `held` (ウィンドウが無ければ `None`) のときの操作 `action` の答え。`Ok` は TRUE で、その後に理由を持つか。
/// `Err` は FALSE と最後のエラー (何も変えない)。
///
/// # 契約
/// - 拒む: ウィンドウが無いか、除く理由が無ければ、FALSE とともに書く最後のエラー
/// - 後: ウィンドウが無ければ ERROR_INVALID_WINDOW_HANDLE。作れば持つ。除けば持たず、元から持たなければ ERROR_INVALID_PARAMETER @kani(user32_shutdown_reason) @test(sake::guests shutblock::the_default_host_matches_windows)
#[flux_rs::spec(fn(Option<bool>, Action) -> Result<bool, WinError>)]
const fn answer(held: Option<bool>, action: Action) -> Result<bool, WinError> {
    match (held, action) {
        (None, _) => Err(WinError::INVALID_WINDOW_HANDLE),
        (Some(_), Action::Create) => Ok(true),
        (Some(true), Action::Destroy) => Ok(false),
        (Some(false), Action::Destroy) => Err(WinError::INVALID_PARAMETER),
    }
}

/// ウィンドウ `hwnd` の理由へ操作 `action` をして答える。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウか既定の IME のウィンドウなら `Unsupported`
/// - 後: [`answer`] の答え @test(sake::guests shutblock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, Action) -> Result<Reply, End>)]
fn change(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32, action: Action) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    super::ime::not_ime(ctx.dll(), hwnd)?;
    let window = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd));
    if window.as_ref().is_some_and(|window| window.thread != thread) {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    match answer(window.as_ref().map(|window| window.shutdown_reason), action) {
        Ok(held) => {
            if let Some(window) = window {
                window.shutdown_reason = held;
            }
            Ok(Reply::Return(TRUE))
        }
        Err(error) => ctx.fail(error, FALSE),
    }
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、NULL か空か 256 語以上の理由なら `Unsupported`
/// - 後: [`answer`] の答え。読めない理由は access violation @test(sake::guests shutblock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`change`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn shutdown_block_reason_create(ctx: &mut Ctx<'_, '_, User>, (hwnd, reason): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ShutdownBlockReasonCreate";
    let at = ctx.at();
    if reason == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredShutdownReason));
    }
    let (_, core, env) = ctx.parts();
    match abi::read_wide(core.process, env, Va::new(reason), REASON_LIMIT).or_raise(at)? {
        Ok(Some(text)) if !text.units().is_empty() => {}
        Ok(_) => return Err(unsupported(API, User32Case::UnmeasuredShutdownReason)),
        Err(reply) => return Ok(reply),
    }
    change(ctx, API, hwnd, Action::Create)
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウなら `Unsupported`
/// - 後: [`answer`] の答え @test(sake::guests shutblock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`change`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn shutdown_block_reason_destroy(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    change(ctx, "ShutdownBlockReasonDestroy", hwnd, Action::Destroy)
}
