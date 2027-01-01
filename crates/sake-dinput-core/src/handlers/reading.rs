//! 装置の状態と能力を読む。

use sake_input_core::dinput::custom::{self, Value};
use sake_input_core::dinput::layout::{Layout, Moves};
use sake_input_core::dinput::{caps, mouse};
use sake_num::{Absent, OrAbsent};
use sake_user32_core::pointer::Travel;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Desk, E_POINTER, View, custom_at, device, done, front, gear, gear_kind};
use crate::cases::Dinput8Case;
use crate::device::DIERR_INVALIDPARAM;
use crate::object::{Edition, Gear, read_to};

/// 取得しているマウス `this` を今まで読む。前に読んでからの動きと、取得していた間の合計。
///
/// # Errors
///
/// マウスでないポインタは拒む。
pub fn read_mouse<D: Desk>(view: &mut View<'_, D>, this: u32) -> Result<(Travel, Travel), Halt> {
    let (edition, _) = gear(view.objects, this)?;
    let feed = device(view.objects, this)?.feed();
    let travel = view.desk.travel(edition, feed);
    read_to(view.objects, this, travel).ok_or(Halt::Refused(Dinput8Case::NotDevice.into()))
}

/// 右・下・前の回転の順の動き。
///
/// # 契約
/// - 後: 合計の三つの軸 @test(a_mouse_state_reports_its_movement)
#[must_use]
pub const fn moves(travel: Travel) -> [i32; 3] {
    [travel.x, travel.y, travel.wheel]
}

/// 自作の形式 `custom` の今の状態。キーボードは取得してからのキーの状態、マウスは相対なら前に読んでからの動き、絶対なら取得していた
/// 間の動きの合計と押しているボタンを [`custom::Custom::write`] で並べる。
fn custom_state<D: Desk>(view: &mut View<'_, D>, this: u32, custom: &custom::Custom, since: u64) -> Result<Vec<u8>, Halt> {
    let size = usize::try_from(custom.size()).map_err(|_| Halt::Broken(sake_core::end::Broken::State("DirectInput の状態の大きさがホストの番地を超えた")))?;
    let mut state = vec![0; size];
    match gear(view.objects, this)?.1 {
        Gear::Keyboard => {
            let keys = view.desk.keys_since(since);
            custom.write(&mut state, |number| Value::Button(keys.get(number).copied().absent_default(Absent::PastEnd)));
        }
        Gear::Mouse(_) => {
            let absolute = device(view.objects, this)?.absolute().absent(Absent::Unset, custom.is_absolute());
            let (moved, total) = read_mouse(view, this)?;
            let [x, y, wheel] = moves(if absolute { total } else { moved });
            let [left, right, middle] = view.desk.buttons();
            let objects = [Value::Axis(x), Value::Axis(y), Value::Axis(wheel), Value::Button(left), Value::Button(right), Value::Button(middle)];
            custom.write(&mut state, |number| objects.get(number).copied().absent(Absent::PastEnd, Value::Button(0)));
        }
    }
    Ok(state)
}

/// IDirectInputDevice8::GetDeviceState — 今の状態を読む。
///
/// # Errors
///
/// 装置でないポインタは拒む。書けない番地は access violation。
///
/// # 契約
/// - 後: [`Device::readable`](crate::device::Device::readable) の失敗の値なら何も書かない。[`Desk::detached`] なら全て 0。他は読めれば、取得してから届いたキーの出来事だけの状態か、前に読んでからのマウスの動きと押しているボタンを書いて DI_OK。最後のエラーは変えない @test(a_mouse_state_reports_its_movement) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
pub fn get_device_state<D: Desk>(mut view: View<'_, D>, (this, size, data): (ComObject, DataLength, Va)) -> Result<Answer, Halt> {
    let gear = gear(view.objects, this.0)?.1;
    let front = front(&mut view, this.0)?;
    let (layout, since) = match device(view.objects, this.0)?.readable(front, size.0) {
        Ok(read) => read,
        Err(result) => return Ok(Answer::new(result)),
    };
    if view.desk.detached(device(view.objects, this.0)?.feed()) {
        let quiet = usize::try_from(size.0).map_err(|_| Halt::Broken(sake_core::end::Broken::State("DirectInput の状態の大きさがホストの番地を超えた")))?;
        view.guest.write(data, &vec![0; quiet])?;
        return Ok(done());
    }
    match (gear, layout) {
        (_, Layout::Custom { number, .. }) => {
            let custom = custom_at(view.formats, number)?;
            let state = custom_state(&mut view, this.0, &custom, since)?;
            view.guest.write(data, &state)?;
        }
        (Gear::Keyboard, _) => {
            let state = view.desk.keys_since(since);
            view.guest.write(data, &state)?;
        }
        (Gear::Mouse(_), Layout::Keyboard) => return Err(Halt::Refused(Dinput8Case::OtherDataFormat.into())),
        (Gear::Mouse(_), Layout::Mouse) => {
            let absolute = device(view.objects, this.0)?.absolute() == Some(true);
            let (moved, total) = read_mouse(&mut view, this.0)?;
            let Travel { x, y, wheel } = if absolute { total } else { moved };
            let state = mouse::state(Moves { x, y, wheel }, view.desk.buttons());
            view.guest.write(data, &state)?;
        }
    }
    Ok(done())
}

/// IDirectInputDevice8::Poll — キーボードとマウスは読むものが無いので、取得の状態だけを答える。
///
/// # Errors
///
/// 装置でないポインタは拒む。
///
/// # 契約
/// - 後: [`Device::poll`](crate::device::Device::poll) の答え @test(a_mouse_state_reports_its_movement) @test(sake::guests dinputcaps::the_default_host_matches_windows)
pub fn poll<D: Desk>(mut view: View<'_, D>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let (edition, _) = gear(view.objects, this.0)?;
    let front = front(&mut view, this.0)?;
    Ok(Answer::new(device(view.objects, this.0)?.poll(front, edition)))
}

/// IDirectInputDevice8::GetCapabilities — DIDEVCAPS を書く。
///
/// # Errors
///
/// 装置でないポインタは拒む。読み書きできない番地は access violation。
///
/// # 契約
/// - 後: NULL は E_POINTER、知らない dwSize は E_INVALIDARG で何も書かず、他は [`caps::words`] を dwSize の後に書いて DI_OK @test(capabilities_need_a_known_size) @test(sake::guests dinputcaps::the_default_host_matches_windows)
pub fn get_capabilities<D: Desk>(mut view: View<'_, D>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (edition, gear) = gear(view.objects, this.0)?;
    if out.get() == 0 {
        return Ok(Answer::new(E_POINTER));
    }
    let size = u32::from_le_bytes(view.guest.read::<4>(out)?);
    let Some(words) = caps::words(gear_kind(gear), edition == Edition::Classic, size) else {
        return Ok(Answer::new(DIERR_INVALIDPARAM));
    };
    let mut at = out;
    for word in words.iter().take(caps::count(size)) {
        at = at.wrapping_add(4);
        view.guest.write(at, &word.to_le_bytes())?;
    }
    Ok(done())
}
