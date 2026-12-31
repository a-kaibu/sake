//! バッファの入力と、知らせのイベント。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Flags};
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use super::super::Dinput8;
use sake_dinput_core::device::{DI_OK, DIERR_ACQUIRED, DIERR_INPUTLOST, DIERR_INVALIDPARAM, DIERR_NOTACQUIRED, E_HANDLE, Standing};
use sake_user32::Travel;
use sake_input_core::dinput::queue::{Buffer, DI_BUFFEROVERFLOW, Feed};
use sake_user32::input::feeds::{Alarm, Listener, Watch};
use sake_dinput_core::appdata::Slot;
use sake_input_core::dinput::edition::{self, Records};
use sake::win::handles::{Handle, Object};
use sake_num::{Absent, OrAbsent};
use sake_dinput_core::object::{Edition, Gear};
use super::super::needs;
use super::*;

/// 取得しているマウス `this` を今まで読む。前に読んでからの動きと、取得していた間の合計。
///
/// # 契約
/// - 拒む: マウスでないポインタなら `End`
/// - 後: [`Dinput8::read_to`] の答え @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinputformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32) -> Result<(Travel, Travel), End>)]
pub(super) fn read_mouse(ctx: &mut Ctx<'_, '_, Dinput8>, this: u32) -> Result<(Travel, Travel), End> {
    let edition = edition(ctx, "IDirectInputDevice8::GetDeviceState", this)?;
    let feed = device(ctx, "IDirectInputDevice8::GetDeviceState", this)?.feed();
    let travel = needs::travel(ctx, edition, feed);
    ctx.dll_mut().read_to(this, travel).ok_or(unsupported("IDirectInputDevice8::GetDeviceState", Dinput8Case::NotDevice))
}

/// 決まった形式のマウスの軸の量: DIPROP_AXISMODE が絶対なら取得していた間の合計、他は前に読んでからの動き。
pub(super) fn axes(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Travel, End> {
    let absolute = device(ctx, api, this)?.absolute() == Some(true);
    let (moved, total) = read_mouse(ctx, this)?;
    Ok(if absolute { total } else { moved })
}

/// 取得した装置の出来事の行き先を開く。前の取得のバッファは、大きさが同じなら引き継ぐ。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 取得した装置の行き先ができる @test(sake::guests dinputdata::the_default_host_matches_windows)
pub(super) fn listen(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<(), End> {
    let held = *device(ctx, api, this)?;
    let shape = shape(ctx, held)?.ok_or(state("取得した DirectInput の装置に形式が無い"))?;
    let listener = match (gear(ctx, api, this)?, edition(ctx, api, this)?) {
        (Gear::Keyboard, _) => Listener::Keyboard,
        (Gear::Mouse(_), Edition::Classic) => Listener::ClassicMouse,
        (Gear::Mouse(_), Edition::Eight) => Listener::Mouse,
    };
    let kept = needs::feed(ctx, held.feed()).map(|watch| watch.feed.buffer().clone()).filter(|buffer| buffer.size() == held.buffer());
    needs::close(ctx, held.feed());
    let absolute = held.absolute().absent(Absent::Unset, shape.is_absolute());
    let feed = Feed::new(shape, kept.absent_with(Absent::NotFound, || Buffer::new(held.buffer())), absolute, moves(held.carried()));
    let window = held.watched();
    let process = ctx.core().process;
    let alarm = held.event().map(|event| Alarm { process, event });
    let number = needs::open(ctx, Watch::new(feed, listener, window, alarm));
    device(ctx, api, this)?.listen(number);
    Ok(())
}

/// IDirectInputDevice8::GetDeviceData — 届いた出来事を緩衝から読む。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。書けないか読めない番地なら access violation
/// - 後: 緩衝していなければ DIERR_NOTBUFFERED、オブジェクトの大きさが 20 でなければ DIERR_INVALIDPARAM、取得していなければ [`Device::readable`] と同じ失敗。読めれば、多くて *count 個 (data が NULL なら捨てるだけ、DIGDD_PEEK なら残す) を書き、*count を書いた数にする。出来事を捨てていれば DI_BUFFEROVERFLOW @test(sake::guests dinputdata::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, DataLength, Va, Va, Flags)) -> Result<Reply, End>)]
pub(crate) fn get_device_data(ctx: &mut Ctx<'_, '_, Dinput8>, (this, object, data, count, flags): (ComObject, DataLength, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetDeviceData";
    let records = edition::records(core_api(ctx, API, this.0)?, object.0);
    if records == Records::Ignore {
        return Ok(Reply::Return(DI_OK));
    }
    let front = front(ctx, API, this.0)?;
    let held = *device(ctx, API, this.0)?;
    if held.buffer() == 0 {
        return Ok(Reply::Return(DIERR_NOTBUFFERED));
    }
    let record = match records {
        Records::Write(len) => len,
        Records::Ignore | Records::Refuse => return Ok(Reply::Return(DIERR_INVALIDPARAM)),
    };
    match held.standing(front) {
        Standing::Idle => return Ok(Reply::Return(DIERR_NOTACQUIRED)),
        Standing::Lost => return Ok(Reply::Return(DIERR_INPUTLOST)),
        Standing::Acquired { .. } => {}
    }
    let want = match ctx.read_or_raise::<u32>(count)? {
        Ok(want) => want,
        Err(reply) => return Ok(reply),
    };
    let watch = needs::feed(ctx, held.feed()).ok_or(state("取得した DirectInput の装置の行き先が無い"))?;
    let read = watch.feed.buffer_mut().read(want, flags.0 & DIGDD_PEEK != 0);
    let taken = u32::try_from(read.items.len()).map_err(|_| state("DirectInput のバッファが 32 ビットを超えた"))?;
    if data.get() != 0 {
        let mut at = data;
        let body = identity(ctx, API, this.0)?;
        for item in &read.items {
            let app = ctx.dll().app.get(Slot { device: body, offset: item.offset });
            let words = [item.offset, item.data, item.stamp.time, item.stamp.sequence, app];
            let bytes = words.map(u32::to_le_bytes);
            if let Err(reply) = ctx.write_or_raise(at, bytes.as_flattened().get(..host_len(record.bytes())).ok_or(state("DIDEVICEOBJECTDATA の大きさが中身を超えた"))?)? {
                return Ok(reply);
            }
            at = Va::new(record.following(at.get()));
        }
    }
    if let Err(reply) = ctx.write_or_raise(count, &taken.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(if read.overflowed { DI_BUFFEROVERFLOW } else { DI_OK }))
}

/// IDirectInputDevice8::SetEventNotification — 状態が変わったときと取得を失ったときに立てるイベントを据える。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 取得していれば DIERR_ACQUIRED、NULL は外して DI_OK、イベントでないハンドルは E_HANDLE、他は [`Device::set_event`] の答え @test(sake::guests dinputnotify::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Handle)) -> Result<Reply, End>)]
pub(crate) fn set_event_notification(ctx: &mut Ctx<'_, '_, Dinput8>, (this, handle): (ComObject, Handle)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SetEventNotification";
    let front = front(ctx, API, this.0)?;
    if acquired(ctx, API, this.0, front)? {
        return Ok(Reply::Return(DIERR_ACQUIRED));
    }
    let event = if handle.0 == 0 {
        None
    } else {
        let Some(Object::Event(signal)) = ctx.core().handles.get(handle) else {
            return Ok(Reply::Return(E_HANDLE));
        };
        Some(signal.object)
    };
    let old = device(ctx, API, this.0)?.event();
    let result = device(ctx, API, this.0)?.set_event(front, event);
    // ハンドルが閉じられてもイベントに触れるように、据えている間は参照を持つ。
    if result == DI_OK {
        let process = ctx.core().process;
        if let Some(event) = event {
            ctx.env().kernel.retain_object(process, event)?;
        }
        if let Some(old) = old {
            ctx.env().kernel.release_object(process, old)?;
        }
    }
    Ok(Reply::Return(result))
}
