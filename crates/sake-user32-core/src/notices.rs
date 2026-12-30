//! 装置の付け外しの知らせの登録 (user32 の `RegisterDeviceNotificationW`・`UnregisterDeviceNotification`)。
//!
//! Windows 実機 (808、guest/rawinput.golden の notify.*・guest/frompt.golden の notify.*) で測った:
//! - 受け手のウィンドウと、絞り込みの大きさ (`dbch_size`) は確かめない。種類 (`dbch_devicetype`) が 0 から 4 なら `ERROR_INVALID_DATA`。
//! - 旗の下の 2 ビットが 3 なら `ERROR_INVALID_FLAGS`。2 は同じ入れ物でも走らせるたびに答えが変わる (拒む)。NULL の絞り込みは `ERROR_INVALID_PARAMETER`。
//! - 成功は、登録ごとに違うハンドルを返して最後のエラーを 0 にする。
//!
//! sake の機械の装置は起動の後に変わらないので、登録への `WM_DEVICECHANGE` は出ない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_winapi::args::{DeviceNotify, Flags, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::error::WinError;
use sake_winapi::word::{FALSE, TRUE};

use crate::inputcase::InputCase;

/// 最初の登録のハンドル。
const FIRST: u32 = 0x0060_0008;
/// 次の登録のハンドルまでの間。
const STEP: u32 = 0x20;

/// プロセスの登録。
#[derive(Debug, Default, Save)]
pub struct Notices {
    given: BTreeSet<u32>,
    count: u32,
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// プロセスの登録。
    pub notices: &'a mut Notices,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: InputCase) -> Halt {
    Halt::Refused(Case::from(case))
}

/// `count` 番目 (0 から) の登録のハンドル。
///
/// # 契約
/// - 拒む: 32 ビットを超えれば `None`
/// - 後: 番号ごとに違う、0 でないハンドル @kani(device_notice_answers)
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
const fn refusal(flags: u32, kind: u32) -> Result<Option<WinError>, InputCase> {
    if flags & !0x1F != 0 {
        return Err(InputCase::NoticeFlags);
    }
    match (flags & 3, kind) {
        (1 | 2, _) => Err(InputCase::NoticeFlags),
        (3, _) => Ok(Some(WinError::INVALID_FLAGS)),
        (_, 0..=4 | 77) => Ok(Some(WinError::INVALID_DATA)),
        (_, 5 | 7) => Ok(None),
        (_, _) => Err(InputCase::NoticeKind),
    }
}

/// `RegisterDeviceNotificationW`。
///
/// # Errors
///
/// 読めない絞り込みと [`refusal`] の拒むもの、尽きたハンドル。
///
/// # 契約
/// - 後: NULL の絞り込みは `ERROR_INVALID_PARAMETER`、[`refusal`] の答えのあるものはそのエラーで NULL。他は新しいハンドルを返して最後のエラーを 0 にする @test(each_registration_has_its_own_handle) @test(sake::guests rawinput::the_default_host_matches_windows)
pub fn register_device_notification_w(mut view: View<'_>, (_recipient, filter, flags): (Hwnd, Va, Flags)) -> Result<Answer, Halt> {
    if filter.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let [_size, kind] = match view.guest.words::<2>(filter) {
        Ok(words) => words,
        Err(Halt::Fault(_)) => return Err(refused(InputCase::UnreadableNoticeFilter)),
        Err(other) => return Err(other),
    };
    if let Some(error) = refusal(flags.0, kind).map_err(refused)? {
        return Ok(Answer::fail(error, 0));
    }
    let handle = handle_of(view.notices.count).ok_or(refused(InputCase::NoticeHandlesExhausted))?;
    view.notices.count = view.notices.count.saturating_add(1);
    view.notices.given.insert(handle);
    Ok(Answer::fail(WinError::SUCCESS, handle))
}

/// `UnregisterDeviceNotification`。
///
/// # Errors
///
/// NULL でなく、渡していないか除いたハンドル (Windows で測っていない)。
///
/// # 契約
/// - 後: NULL は `ERROR_INVALID_HANDLE` で FALSE。他は登録を除いて最後のエラーを 0 にして TRUE @test(each_registration_has_its_own_handle) @test(sake::guests rawinput::the_default_host_matches_windows)
pub fn unregister_device_notification(view: View<'_>, (handle,): (DeviceNotify,)) -> Result<Answer, Halt> {
    if handle.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    if !view.notices.given.remove(&handle.0) {
        return Err(refused(InputCase::ForeignNotice));
    }
    Ok(Answer::fail(WinError::SUCCESS, TRUE))
}
