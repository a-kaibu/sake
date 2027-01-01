//! SetWaitableTimer・SetWaitableTimerEx・CancelWaitableTimer の入口。引数を確かめる順と最後のエラーを決め、タイマの
//! 覚えと時計への操作は [`Timers`] に頼む。

use core::num::NonZeroU64;

use kome::ObjectId;
use sake_winapi::args::{Bool32, Handle, Millis, Param, Period};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::cycle_period;
use super::reason::refusal;

#[cfg(test)]
mod tests;

/// タイマに合わせる内容。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Armed {
    /// 期限 (100 ナノ秒単位。負なら今からの相対、0 以上なら 1601 年からの UTC の絶対)。
    pub due: i64,
    /// 周期のナノ秒。一度だけなら `None`。
    pub period: Option<NonZeroU64>,
    /// 完了の手続きの番地 (0 なら無し)。
    pub routine: Va,
    /// 完了の手続きに渡す値。
    pub argument: u32,
}

/// 待機可能タイマの関数の触る所。
pub trait Timers {
    /// ハンドル `handle` のタイマの合図。タイマを変えられないハンドルなら、そのエラー。
    ///
    /// # Errors
    /// 扱わないハンドルは、`api` の扱わない使い方。
    fn timer(&mut self, api: &'static str, handle: Handle) -> Result<Result<ObjectId, WinError>, Halt>;

    /// 呼んだプロセスのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// タイマを `armed` に合わせ、合図を 0 に戻す。前の設定と、積まれて呼ばれていない完了の手続きは外れる。期限の列の席が
    /// 取れなければ、何も変えずに偽。
    ///
    /// # Errors
    /// 内部の障害。
    fn arm(&mut self, timer: ObjectId, armed: Armed) -> Result<bool, Halt>;

    /// タイマを (周期の繰り返しと完了の手続きも) 止める。合図はそのまま。
    ///
    /// # Errors
    /// 内部の障害。
    fn disarm(&mut self, timer: ObjectId) -> Result<(), Halt>;
}

/// `SetWaitableTimer` と `SetWaitableTimerEx` の、理由の後の引数。
struct Setting {
    due: Va,
    period: Period,
    routine: Va,
    argument: Param,
    resume: bool,
}

/// タイマ `handle` を `setting` に合わせる。
fn set(state: &mut dyn Timers, api: &'static str, handle: Handle, Setting { due, period, routine, argument, resume }: Setting) -> Result<Answer, Halt> {
    let Ok(period) = cycle_period(period.0) else { return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)) };
    let timer = match state.timer(api, handle)? {
        Ok(timer) => timer,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    let due = i64::from_le_bytes(state.guest().read::<8>(due)?);
    if !state.arm(timer, Armed { due, period, routine, argument: argument.0 })? {
        return Ok(Answer::fail(WinError::NO_SYSTEM_RESOURCES, FALSE));
    }
    Ok(Answer::fail(if resume { WinError::NOT_SUPPORTED } else { WinError::SUCCESS }, TRUE))
}

/// `SetWaitableTimer(タイマ, 期限, 周期, 完了の手続き, 渡す値, 復帰)`。
///
/// # 契約
/// - 拒む: 期限を読めなければアクセス違反。扱わないハンドル
/// - 後: 期限の列の席が取れなければ何も変えずに ERROR_NO_SYSTEM_RESOURCES で FALSE。合わせれば TRUE で最後のエラーは 0、復帰の指定があれば ERROR_NOT_SUPPORTED。負の周期なら (ハンドルより先に) ERROR_INVALID_PARAMETER、タイマでないか無いハンドルなら ERROR_INVALID_HANDLE で FALSE @test(a_timer_is_armed_with_what_was_asked) @test(sake::guests waittimer::the_default_host_matches_windows) @test(sake::guests waitcycle::the_default_host_matches_windows) @test(sake::guests timerapc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_waitable_timer(state: &mut dyn Timers, (handle, due, period, routine, argument, resume): (Handle, Va, Period, Va, Param, Bool32)) -> Result<Answer, Halt> {
    set(state, "SetWaitableTimer", handle, Setting { due, period, routine, argument, resume: resume.0 != 0 })
}

/// `SetWaitableTimerEx(タイマ, 期限, 周期, 完了の手続き, 渡す値, 理由, 遅れてよいミリ秒)`。遅れてよい時間は、期限の時計の
/// 割り込みで合図するので使わない。理由があれば、復帰の指定があるのと同じ。
///
/// # 契約
/// - 拒む: [`set_waitable_timer`] と [`refusal`] の拒むもの
/// - 後: 負の周期は理由を読む前に断る (guest/timerapc.golden の reason unreadable period)。断る理由なら、そのエラーで FALSE @test(a_negative_period_is_refused_before_the_reason) @test(sake::guests timerapc::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn set_waitable_timer_ex(state: &mut dyn Timers, (handle, due, period, routine, argument, reason, _tolerable): (Handle, Va, Period, Va, Param, Va, Millis)) -> Result<Answer, Halt> {
    if cycle_period(period.0).is_err() {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let explaining = reason.get() != 0;
    if explaining && let Some(error) = refusal(&mut state.guest(), reason)? {
        return Ok(Answer::fail(error, FALSE));
    }
    set(state, "SetWaitableTimerEx", handle, Setting { due, period, routine, argument, resume: explaining })
}

/// `CancelWaitableTimer(タイマ)`。
///
/// # 契約
/// - 拒む: 扱わないハンドル
/// - 後: 待機可能タイマならタイマを止めて、動いていたかによらず TRUE (guest/waittimer.golden の cancel_armed・cancel_again)。最後のエラーは変えない。タイマでないか無いハンドルなら ERROR_INVALID_HANDLE で FALSE @test(a_timer_is_armed_with_what_was_asked) @test(sake::guests waittimer::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn cancel_waitable_timer(state: &mut dyn Timers, (handle,): (Handle,)) -> Result<Answer, Halt> {
    match state.timer("CancelWaitableTimer", handle)? {
        Ok(timer) => {
            state.disarm(timer)?;
            Ok(Answer::new(TRUE))
        }
        Err(error) => Ok(Answer::fail(error, FALSE)),
    }
}
