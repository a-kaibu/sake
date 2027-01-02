//! 協調の水準と、装置を獲得して手放すことと、緩衝の行き先。

use sake_input_core::dinput::queue::Listener;
use sake_input_core::dinput::queue::{Buffer, Feed};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{ComObject, Flags, Hwnd};
use sake_winapi::step::{Answer, Halt};

use super::{Desk, Listening, View, answer, device, front, gear, shape};
use crate::cases::Dinput8Case;
use crate::device::{Before, DI_OK, DIERR_ACQUIRED, E_HANDLE, LevelAnswer, Standing, error_after_acquire, error_after_unacquire, level};
use crate::object::{Edition, Gear, Kind, mark_at, read_to};

/// 装置を取得しているか (取得している間は形式も協調レベルも変えられない)。
///
/// # Errors
///
/// 装置でないポインタは拒む。
pub fn acquired<D: Desk>(view: &mut View<'_, D>, this: u32) -> Result<bool, Halt> {
    let front = front(view, this)?;
    Ok(matches!(device(view.objects, this)?.standing(front), Standing::Acquired { .. }))
}

/// IDirectInputDevice8::SetCooperativeLevel — 取得の仕方とウィンドウを据える。
///
/// # Errors
///
/// 装置でないポインタ、無いウィンドウは拒む。
///
/// # 契約
/// - 後: 取得していれば (旗とウィンドウに依らず) DIERR_ACQUIRED、[`level`] の失敗の値、子ウィンドウなら E_HANDLE、他は据えて DI_OK。最後のエラーは変えない @test(the_level_is_set_while_idle) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
pub fn set_cooperative_level<D: Desk>(mut view: View<'_, D>, (this, hwnd, flags): (ComObject, Hwnd, Flags)) -> Result<Answer, Halt> {
    // 取得している間は、旗とウィンドウを確かめる前に断る (guest/dinput8.golden の background.coop.bad・no_window)。
    if acquired(&mut view, this.0)? {
        return Ok(Answer::new(DIERR_ACQUIRED));
    }
    let wanted = match level(hwnd, flags.0) {
        LevelAnswer::Set(wanted) => wanted,
        LevelAnswer::Fail(result) => return Ok(Answer::new(result)),
    };
    if hwnd.0 != 0 && !view.desk.attachable(hwnd).ok_or(Halt::Refused(Dinput8Case::MissingWindow.into()))? {
        return Ok(Answer::new(E_HANDLE));
    }
    let front = front(&mut view, this.0)?;
    Ok(Answer::new(device(view.objects, this.0)?.set_level(front, wanted)))
}

/// 前面を失った取得の、失うまでのマウスの動きを合計に足す。取得し直すか放す前に一度だけ呼ぶ。
fn settle_lost<D: Desk>(view: &mut View<'_, D>, this: u32) -> Result<(), Halt> {
    let front = front(view, this)?;
    let held = device(view.objects, this)?;
    if held.standing(front) != Standing::Lost {
        return Ok(());
    }
    let (window, feed) = (held.window(), held.feed());
    let (edition, _) = gear(view.objects, this)?;
    if let Some(travel) = view.desk.left(edition, window, feed) {
        read_to(view.objects, this, travel);
    }
    Ok(())
}

/// 取得した装置の出来事の行き先を開く。前の取得のバッファは、大きさが同じなら引き継ぐ。
fn listen<D: Desk>(view: &mut View<'_, D>, this: u32) -> Result<(), Halt> {
    let held = *device(view.objects, this)?;
    let shape = shape(view.formats, held)?.ok_or(Halt::Broken(sake_core::end::Broken::State("取得した DirectInput の装置に形式が無い")))?;
    let (edition, gear) = gear(view.objects, this)?;
    let listener = match (gear, edition) {
        (Gear::Keyboard, _) => Listener::Keyboard,
        (Gear::Mouse(_), Edition::Classic) => Listener::ClassicMouse,
        (Gear::Mouse(_), Edition::Eight) => Listener::Mouse,
    };
    let kept = view.desk.buffer(held.feed()).filter(|buffer| buffer.size() == held.buffer());
    view.desk.close(held.feed());
    let absolute = held.absolute().absent(Absent::Unset, shape.is_absolute());
    let carried = held.carried();
    let feed = Feed::new(shape, kept.absent_with(Absent::NotFound, || Buffer::new(held.buffer())), absolute, [carried.x, carried.y, carried.wheel]);
    let number = view.desk.open(Listening { feed, listener, window: held.watched(), event: held.event(), exclusive: held.exclusive() });
    device(view.objects, this)?.listen(number);
    Ok(())
}

/// `edition` の装置を取得する前の、最後のエラーに効く様子: dinput.dll は、どれかの dinput.dll の装置を取得していて失っていないか。
/// dinput8.dll は、dinput8.dll の装置をまだ取得したことが無いかと、前面に結び付いた装置を取得していて失っていないか。
fn before<D: Desk>(view: &View<'_, D>, edition: Edition) -> Before {
    if edition == Edition::Eight {
        return Before::Eight { first: !*view.acquired, others: holding(view, Edition::Eight, true) };
    }
    Before::Classic { others: holding(view, Edition::Classic, false) }
}

/// `edition` の装置を取得していて失っていないか。`bound` なら前面に結び付いた取得だけを数える。
fn holding<D: Desk>(view: &View<'_, D>, edition: Edition, bound: bool) -> bool {
    for kind in view.objects.kinds() {
        if let Kind::Device(made, _, device) = kind
            && made == edition
            && (!bound || device.window().is_some())
            && let Standing::Acquired { .. } = device.standing(view.desk.front(device.window()))
        {
            return true;
        }
    }
    false
}

/// IDirectInputDevice8::Acquire — 装置を取得する。
///
/// # Errors
///
/// 装置でないポインタは拒む。
///
/// # 契約
/// - 後: [`Device::acquire`](crate::device::Device::acquire) の答えと、成功すれば [`error_after_acquire`] の最後のエラー。取得したマウスの動きは、取得してからのものだけになる @test(acquiring_needs_a_format) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows)
pub fn acquire<D: Desk>(mut view: View<'_, D>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let (edition, gear) = gear(view.objects, this.0)?;
    let events = view.desk.events(gear);
    let front = front(&mut view, this.0)?;
    let before = before(&view, edition);
    settle_lost(&mut view, this.0)?;
    let acquired = device(view.objects, this.0)?.acquire(front, events);
    let mut error = None;
    if acquired.result == DI_OK {
        if matches!(before, Before::Eight { .. }) {
            *view.acquired = true;
        }
        listen(&mut view, this.0)?;
        let feed = device(view.objects, this.0)?.feed();
        let travel = view.desk.travel(edition, feed);
        mark_at(view.objects, this.0, travel);
        error = error_after_acquire(before, acquired.foreground);
    }
    Ok(answer(acquired.result, error))
}

/// IDirectInputDevice8::Unacquire — 装置を放す。
///
/// # Errors
///
/// 装置でないポインタは拒む。
///
/// # 契約
/// - 後: [`Device::unacquire`](crate::device::Device::unacquire) の答えと、[`error_after_unacquire`] の最後のエラー @test(acquiring_needs_a_format) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
pub fn unacquire<D: Desk>(mut view: View<'_, D>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let (edition, _) = gear(view.objects, this.0)?;
    let front = front(&mut view, this.0)?;
    settle_lost(&mut view, this.0)?;
    let feed = device(view.objects, this.0)?.feed();
    let travel = view.desk.travel(edition, feed);
    let result = device(view.objects, this.0)?.unacquire(front);
    if result == DI_OK {
        read_to(view.objects, this.0, travel);
        view.desk.stop(feed);
    }
    Ok(answer(result, error_after_unacquire(edition, result)))
}
