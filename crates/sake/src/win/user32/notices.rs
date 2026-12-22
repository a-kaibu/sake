//! 装置の付け外しの知らせの登録 (user32 の RegisterDeviceNotificationW・UnregisterDeviceNotification)。
//!
//! Windows 実機 (808、guest/rawinput.golden の notify.*・guest/frompt.golden の notify.*) で測った:
//! - 受け手のウィンドウと、絞り込みの大きさ (dbch_size) は確かめない。種類 (dbch_devicetype) が 0 から 4 なら ERROR_INVALID_DATA。
//! - 旗の下の 2 ビットが 3 なら ERROR_INVALID_FLAGS。2 は同じ入れ物でも走らせるたびに答えが変わる (拒む)。NULL の絞り込みは ERROR_INVALID_PARAMETER。
//! - 成功は、登録ごとに違うハンドルを返して最後のエラーを 0 にする。
//!
//! sake の機械の装置は起動の後に変わらないので、登録への WM_DEVICECHANGE は出ない。

use std::collections::BTreeSet;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(User32, "RegisterDeviceNotificationW", register_device_notification_w, loads Notice),
    api!(User32, "UnregisterDeviceNotification", unregister_device_notification),
];

/// 最初の登録のハンドル。
const FIRST: u32 = 0x0060_0008;
/// 次の登録のハンドルまでの間。
const STEP: u32 = 0x20;

/// プロセスの登録。
#[derive(Debug, Default)]
pub struct Notices {
    given: BTreeSet<u32>,
    count: u32,
}

/// `count` 番目 (0 から) の登録のハンドル。
///
/// # 契約
/// - 拒む: 32 ビットを超えれば `None`
/// - 後: 番号ごとに違う、0 でないハンドル @kani(device_notice_answers)
///
/// 篩型で絞らない: 番号はどの値でも (溢れは `None`)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
const fn handle_of(count: u32) -> Option<u32> {
    match count.checked_mul(STEP) {
        Some(offset) => offset.checked_add(FIRST),
        None => None,
    }
}

/// 旗 `flags` と絞り込みの種類 `kind` の登録の答え。
///
/// # 契約
/// - 拒む: ウィンドウでない受け手 (下の 2 ビットが 1 か 2)、4・8・16 の外の旗、DBT_DEVTYP_HANDLE (6) と 7 より大きい 77 でない種類 (Windows で測っていない)
/// - 後: 受けるなら `None`、他は最後のエラー @kani(device_notice_answers) @test(sake::guests frompt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗と種類はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<Option<WinError>, User32Case>)]
const fn refusal(flags: u32, kind: u32) -> Result<Option<WinError>, User32Case> {
    if flags & !0x1F != 0 {
        return Err(User32Case::NoticeFlags);
    }
    match (flags & 3, kind) {
        (1 | 2, _) => Err(User32Case::NoticeFlags),
        (3, _) => Ok(Some(WinError::INVALID_FLAGS)),
        (_, 0..=4 | 77) => Ok(Some(WinError::INVALID_DATA)),
        (_, 5 | 7) => Ok(None),
        (_, _) => Err(User32Case::NoticeKind),
    }
}

/// # 契約
/// - 拒む: 読めない絞り込みと [`refusal`] の拒むもの、尽きたハンドル
/// - 後: NULL の絞り込みは ERROR_INVALID_PARAMETER、[`refusal`] の答えのあるものはそのエラーで NULL。他は新しいハンドルを返して最後のエラーを 0 にする @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 登録した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn register_device_notification_w(ctx: &mut Ctx<'_, '_, User>, (_recipient, filter, flags): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegisterDeviceNotificationW";
    if filter == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let [_size, kind] = abi::read_value::<[u32; 2]>(ctx.process(), ctx.env(), Va::new(filter)).or_unsupported(API, User32Case::UnreadableNoticeFilter)?;
    if let Some(error) = refusal(flags, kind).map_err(|case| unsupported(API, case))? {
        return ctx.fail(error, 0);
    }
    let notices = &mut ctx.dll_mut().local.notices;
    let handle = handle_of(notices.count).ok_or(unsupported(API, User32Case::NoticeHandlesExhausted))?;
    notices.count = notices.count.saturating_add(1);
    notices.given.insert(handle);
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(handle))
}

/// # 契約
/// - 拒む: NULL でなく、渡していないか除いたハンドル (Windows で測っていない)
/// - 後: NULL は ERROR_INVALID_HANDLE で FALSE。他は登録を除いて最後のエラーを 0 にして TRUE @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 除いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn unregister_device_notification(ctx: &mut Ctx<'_, '_, User>, (handle,): (u32,)) -> Result<Reply, End> {
    if handle == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    if !ctx.dll_mut().local.notices.given.remove(&handle) {
        return Err(unsupported("UnregisterDeviceNotification", User32Case::ForeignNotice));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
