//! バッファの入力と、知らせのイベント。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::{Reply, state};
use sake::win::args::{ComObject, DataLength, Flags};
use sake::win::ctx::Ctx;
use super::super::Dinput8;
use sake_dinput_core::device::{DI_OK, DIERR_ACQUIRED, DIERR_INPUTLOST, DIERR_INVALIDPARAM, DIERR_NOTACQUIRED, E_HANDLE, Standing};
use sake_input_core::dinput::queue::DI_BUFFEROVERFLOW;
use sake_dinput_core::appdata::Slot;
use sake_input_core::dinput::edition::{self, Records};
use sake::win::handles::{Handle, Object};
use super::super::needs;
use super::*;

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
    if matches!(device(ctx, API, this.0)?.standing(front), Standing::Acquired { .. }) {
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
