//! 協調の水準と、装置を獲得して手放すこと。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags};
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use super::super::Dinput8;
use sake_dinput_core::device::{Before, DI_OK, DIERR_ACQUIRED, E_HANDLE, Front, LevelAnswer, Standing, error_after_acquire, error_after_unacquire, level};
use super::super::needs;
use super::*;

/// 装置を取得しているか (取得している間は形式も協調レベルも変えられない)。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::standing`] が取得中なら真 @test(sake::guests dinput8::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32, Front) -> Result<bool, End>)]
pub(super) fn acquired(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32, front: Front) -> Result<bool, End> {
    Ok(matches!(device(ctx, api, this)?.standing(front), Standing::Acquired { .. }))
}

/// IDirectInputDevice8::SetCooperativeLevel — 取得の仕方とウィンドウを据える。
///
/// # 契約
/// - 拒む: 装置でないポインタ、[`level`] の測っていない旗、無いウィンドウなら `End`
/// - 後: 取得していれば (旗とウィンドウに依らず) DIERR_ACQUIRED、[`level`] の失敗の値、子ウィンドウなら E_HANDLE、他は据えて DI_OK。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Hwnd, Flags)) -> Result<Reply, End>)]
pub(crate) fn set_cooperative_level(ctx: &mut Ctx<'_, '_, Dinput8>, (this, hwnd, flags): (ComObject, Hwnd, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SetCooperativeLevel";
    let front = front(ctx, API, this.0)?;
    // 取得している間は、旗とウィンドウを確かめる前に断る (guest/dinput8.golden の background.coop.bad・no_window)。
    if acquired(ctx, API, this.0, front)? {
        return Ok(Reply::Return(DIERR_ACQUIRED));
    }
    let level = match level(hwnd, flags.0) {
        LevelAnswer::Set(level) => level,
        LevelAnswer::Fail(result) => return Ok(Reply::Return(result)),
        LevelAnswer::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherCooperativeFlags)),
    };
    if hwnd.0 != 0 && !needs::attachable(ctx, API, hwnd)? {
        return Ok(Reply::Return(E_HANDLE));
    }
    Ok(Reply::Return(device(ctx, API, this.0)?.set_level(front, level)))
}

/// 前面を失った取得の、失うまでのマウスの動きを合計に足す。取得し直すか放す前に一度だけ呼ぶ。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 失った取得のマウスは、ウィンドウが活性でなくなったときまで読んだことになる。他は何も変えない @test(sake::guests dinputfg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32, Front) -> Result<(), End>)]
pub(super) fn settle_lost(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32, front: Front) -> Result<(), End> {
    let held = device(ctx, api, this)?;
    if held.standing(front) != Standing::Lost {
        return Ok(());
    }
    let (window, feed) = (held.window(), held.feed());
    let edition = edition(ctx, api, this)?;
    if let Some(travel) = needs::left(ctx, edition, window, feed) {
        ctx.dll_mut().read_to(this, travel);
    }
    Ok(())
}

/// IDirectInputDevice8::Acquire — 装置を取得する。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::acquire`] の答えと、成功すれば [`error_after_acquire`] の最後のエラー。取得したマウスの動きは、取得してからのものだけになる @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn acquire(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::Acquire";
    let events = needs::events(ctx, gear(ctx, API, this.0)?);
    let edition = edition(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    let before = before(ctx, edition);
    settle_lost(ctx, API, this.0, front)?;
    let answer = device(ctx, API, this.0)?.acquire(front, events);
    if answer.result == DI_OK {
        if matches!(before, Before::Eight { .. }) {
            ctx.dll_mut().acquired = true;
        }
        listen(ctx, API, this.0)?;
        let feed = device(ctx, API, this.0)?.feed();
        let travel = needs::travel(ctx, edition, feed);
        ctx.dll_mut().mark_at(this.0, travel);
        if let Some(error) = error_after_acquire(before, answer.foreground) {
            ctx.set_last_error(error)?;
        }
    }
    Ok(Reply::Return(answer.result))
}

/// IDirectInputDevice8::Unacquire — 装置を放す。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::unacquire`] の答えと、[`error_after_unacquire`] の最後のエラー @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn unacquire(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::Unacquire";
    let front = front(ctx, API, this.0)?;
    let edition = edition(ctx, API, this.0)?;
    settle_lost(ctx, API, this.0, front)?;
    let feed = device(ctx, API, this.0)?.feed();
    let travel = needs::travel(ctx, edition, feed);
    let result = device(ctx, API, this.0)?.unacquire(front);
    if result == DI_OK {
        ctx.dll_mut().read_to(this.0, travel);
        if let Some(watch) = needs::feed(ctx, feed) {
            watch.stop();
        }
    }
    if let Some(error) = error_after_unacquire(edition, result) {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(result))
}
