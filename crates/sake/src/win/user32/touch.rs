//! タッチの入力を受けるウィンドウ (user32 の RegisterTouchWindow・UnregisterTouchWindow・IsTouchWindow)。
//!
//! Windows 実機 (808、guest/rawinput.golden の touch.*) で測った: 旗はウィンドウに残り、登録し直すと置き換わる。登録していない
//! ウィンドウの IsTouchWindow は FALSE で旗に触れず、UnregisterTouchWindow は TRUE。知らない旗は ERROR_INVALID_FLAGS、無い
//! ウィンドウは ERROR_INVALID_WINDOW_HANDLE。成功は最後のエラーを変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::{InputCase, User32Case};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::{Hwnd, User};

/// 関数の表。
pub static APIS: [Api; 3] = [
    api!(User32, "RegisterTouchWindow", register_touch_window, loads Unmeasured),
    api!(User32, "UnregisterTouchWindow", unregister_touch_window),
    api!(User32, "IsTouchWindow", is_touch_window),
];

/// 掌を待たずに知らせる (TWF_WANTPALM)。
const WANT_PALM: u32 = 2;
/// Windows が受ける旗の全て (TWF_FINETOUCH・TWF_WANTPALM)。
const KNOWN: u32 = 1 | WANT_PALM;

/// RegisterTouchWindow の旗 `flags` を受けるか。
///
/// # 契約
/// - 拒む: TWF_FINETOUCH (Windows で測っていない)
/// - 後: 知らない旗は偽、0 と TWF_WANTPALM は真 @kani(touch_flags) @test(sake::guests rawinput::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Result<bool, InputCase>)]
const fn accepted(flags: u32) -> Result<bool, InputCase> {
    if flags & !KNOWN != 0 {
        Ok(false)
    } else if flags == 0 || flags == WANT_PALM {
        Ok(true)
    } else {
        Err(InputCase::FineTouch)
    }
}

/// # 契約
/// - 拒む: [`accepted`] の拒むもの
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、知らない旗は ERROR_INVALID_FLAGS で FALSE。他はウィンドウに旗を置いて TRUE @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn register_touch_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, flags): (u32, u32)) -> Result<Reply, End> {
    let fits = accepted(flags).map_err(|case| unsupported("RegisterTouchWindow", case))?;
    if ctx.dll().window(hwnd).is_none() {
        return super::imewnd::missing(ctx, hwnd, FALSE);
    }
    if !fits {
        return ctx.fail(WinError::INVALID_FLAGS, FALSE);
    }
    ctx.dll_mut().touches.insert(Hwnd(hwnd), flags);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 無いウィンドウ (Windows で測っていない)
/// - 後: 登録を除いて (登録していなくても) TRUE @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn unregister_touch_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    ctx.dll().window(hwnd).ok_or(unsupported("UnregisterTouchWindow", User32Case::MissingWindow))?;
    ctx.dll_mut().touches.remove(&Hwnd(hwnd));
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 無いウィンドウと、書けない受け取り先 (Windows で測っていない)
/// - 後: 登録があれば旗を書いて TRUE、無ければ受け取り先に触れずに FALSE @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn is_touch_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IsTouchWindow";
    ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let Some(flags) = ctx.dll().touches.get(&Hwnd(hwnd)).copied() else {
        return Ok(Reply::Return(FALSE));
    };
    abi::write_u32(ctx.process(), ctx.env(), Va::new(out), flags).or_unsupported(API, InputCase::UnwritableTouchFlags)?;
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
