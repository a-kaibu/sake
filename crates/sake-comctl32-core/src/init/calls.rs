//! コモンコントロールの初期化 (comctl32 の `InitCommonControls`・`InitCommonControlsEx`)。
//!
//! Windows 実機 (comctl32 5.82、guest/commctl.golden) で測った決まり:
//! - `InitCommonControls` は何もしない (最後のエラーも変えない)。
//! - `InitCommonControlsEx` は大きさが 8 でなければ FALSE。種類のビット 14 から 30 のどれかがあれば FALSE
//!   (ICC_STANDARD_CLASSES・ICC_LINK_CLASS など comctl32 6 の種類)。他は TRUE で、ビット 0 から 7 の種類を
//!   二度目に登録すると (クラスが既にあるので) 最後のエラーが ERROR_CLASS_ALREADY_EXISTS になる。
//!   どの失敗も最後のエラーを変えない。

use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Asked, Decision, decide};
use crate::cases::Comctl32Case;

#[cfg(test)]
mod tests;

/// InitCommonControlsEx の借りるもの。
pub struct Registry<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 登録した種類 (user32 のクラスの登録)。
    pub registered: &'a mut u32,
}

/// `InitCommonControls()`。何もしない。
///
/// # Errors
///
/// 無い。
pub const fn init_common_controls((): (), (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(0))
}

/// `InitCommonControlsEx(init)`。
///
/// # Errors
///
/// 読めない構造は access violation。ビット 8 から 13 の二度目の登録 (Windows で測っていない) は扱わない。
pub fn init_common_controls_ex(mut view: Registry<'_>, (init,): (Va,)) -> Result<Answer, Halt> {
    let bytes = view.guest.read::<8>(init)?;
    let [s0, s1, s2, s3, c0, c1, c2, c3] = bytes;
    let asked = Asked { size: u32::from_le_bytes([s0, s1, s2, s3]), classes: u32::from_le_bytes([c0, c1, c2, c3]) };
    match decide(asked, *view.registered) {
        Decision::Refuse => Ok(Answer::new(FALSE)),
        Decision::Unmeasured => Err(Halt::Refused(Comctl32Case::RepeatedLaterClasses.into())),
        Decision::Register { registered, again } => {
            *view.registered = registered;
            Ok(if again { Answer::fail(WinError::CLASS_ALREADY_EXISTS, TRUE) } else { Answer::new(TRUE) })
        }
    }
}
