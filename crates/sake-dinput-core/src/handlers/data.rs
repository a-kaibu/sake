//! 緩衝した出来事を読む。

use super::Taking;
use sake_input_core::dinput::edition::{self, Records};
use sake_input_core::dinput::queue::DI_BUFFEROVERFLOW;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Desk, View, api, device, done, front, gear};
use crate::appdata::Slot;
use crate::device::{DI_OK, DIERR_INPUTLOST, DIERR_INVALIDPARAM, DIERR_NOTACQUIRED, Standing};

/// 緩衝していない装置の GetDeviceData の答え。
const DIERR_NOTBUFFERED: u32 = 0x8004_0207;
/// DIGDD_PEEK。
const DIGDD_PEEK: u32 = 1;

/// IDirectInputDevice8::GetDeviceData — 届いた出来事を緩衝から読む。
///
/// # Errors
///
/// 装置でないポインタは拒む。書けないか読めない番地は access violation。
///
/// # 契約
/// - 後: 緩衝していなければ DIERR_NOTBUFFERED、オブジェクトの大きさが合わなければ DIERR_INVALIDPARAM、取得していなければ [`Device::readable`](crate::device::Device::readable) と同じ失敗。読めれば、多くて *count 個 (data が NULL なら捨てるだけ、DIGDD_PEEK なら残す) を書き、*count を書いた数にする。出来事を捨てていれば DI_BUFFEROVERFLOW @test(buffered_events_are_counted) @test(sake::guests dinputdata::the_default_host_matches_windows)
pub fn get_device_data<D: Desk>(mut view: View<'_, D>, (this, object, data, count, flags): (ComObject, DataLength, Va, Va, Flags)) -> Result<Answer, Halt> {
    let (edition, _) = gear(view.objects, this.0)?;
    let records = edition::records(api(edition), object.0, super::format::sizes(view.word));
    if records == Records::Ignore {
        return Ok(done());
    }
    let front = front(&mut view, this.0)?;
    let held = *device(view.objects, this.0)?;
    if held.buffer() == 0 {
        return Ok(Answer::new(DIERR_NOTBUFFERED));
    }
    let record = match records {
        Records::Write(len) => len,
        Records::Ignore | Records::Refuse => return Ok(Answer::new(DIERR_INVALIDPARAM)),
    };
    match held.standing(front) {
        Standing::Idle => return Ok(Answer::new(DIERR_NOTACQUIRED)),
        Standing::Lost => return Ok(Answer::new(DIERR_INPUTLOST)),
        Standing::Acquired { .. } => {}
    }
    let want = u32::from_le_bytes(view.guest.read::<4>(count)?);
    let read = view.desk.read(held.feed(), Taking { want, peek: flags.0 & DIGDD_PEEK != 0 }).ok_or(broken("取得した DirectInput の装置の行き先が無い"))?;
    let taken = u32::try_from(read.items.len()).map_err(|_| broken("DirectInput のバッファが 32 ビットを超えた"))?;
    if data.get() != 0 {
        let mut at = data;
        let body = view.objects.identity(this.0).ok_or(broken("DirectInput の装置の番号が無い"))?;
        for item in &read.items {
            let app = view.app.get(Slot { device: body, offset: item.offset });
            let mut bytes = [item.offset, item.data, item.stamp.time, item.stamp.sequence].map(u32::to_le_bytes).as_flattened().to_vec();
            bytes.extend_from_slice(&app.to_le_bytes());
            let length = usize::try_from(record.bytes()).ok().and_then(|length| bytes.get(..length));
            view.guest.write(at, length.ok_or(broken("DIDEVICEOBJECTDATA の大きさが中身を超えた"))?)?;
            at = Va::new(record.following(at.get()));
        }
    }
    view.guest.write(count, &taken.to_le_bytes())?;
    Ok(Answer::new(if read.overflowed { DI_BUFFEROVERFLOW } else { DI_OK }))
}

/// 内部の障害。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(sake_core::end::Broken::State(what))
}
