//! GetProperty と SetProperty。

use sake_input_core::dinput::custom;
use sake_input_core::dinput::edition::Api as Abi;
use sake_input_core::dinput::property;
use sake_input_core::dinput::property::{Answer as Read, Change, Header};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{Desk, View, api, device, done, front, gear, gear_kind, shape};
use crate::appdata::Slot;
use crate::cases::Dinput8Case;
use crate::device::{DI_OK, DIERR_ACQUIRED, DIERR_INVALIDPARAM, S_FALSE};

/// 名前の欄の長さ (WCHAR)。
const NAME_FIELD: usize = 260;
/// 力の強さ・死角・飽和の最大。
const FFGAIN_MAX: u32 = 10_000;

/// プロパティの引数を読んだもの。
struct Asked {
    held: crate::device::Device,
    id: u32,
    gear: custom::Kind,
    api: Abi,
    header: Header,
}

/// プロパティの引数を読む: 装置・プロパティの番号・DIPROPHEADER の四つの語。
fn asked<D: Desk>(view: &mut View<'_, D>, this: u32, id: Va, header: Va) -> Result<Asked, Halt> {
    let held = *device(view.objects, this)?;
    let bytes = view.guest.read::<16>(header)?;
    let (words, _) = bytes.as_chunks::<4>();
    let [size, header_size, object, how] = core::array::from_fn(|at| words.get(at).copied().map(u32::from_le_bytes).absent_default(Absent::PastEnd));
    let (edition, gear) = gear(view.objects, this)?;
    Ok(Asked { held, id: id.get(), gear: gear_kind(gear), api: api(edition), header: Header { size, header_size, object, how, pointer: view.word.size() } })
}

/// IDirectInputDevice8::GetProperty。
///
/// # Errors
///
/// 装置でないポインタと Windows で測っていない引数は拒む。読めないか書けない番地は access violation。
///
/// # 契約
/// - 後: 引数の誤りは [`property::get`] の値。他は dwData か範囲か名前を書いて返す値 @test(properties_read_back) @test(sake::guests dinputproperty::the_default_host_matches_windows)
pub fn get_property<D: Desk>(mut view: View<'_, D>, (this, property, header): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Asked { held, id, gear: kind, api, header: words } = asked(&mut view, this.0, property, header)?;
    let data = header.wrapping_add(16);
    let shaped = shape(view.formats, held)?;
    let absolute_default = shaped.as_ref().is_some_and(sake_input_core::dinput::queue::Shape::is_absolute);
    let (result, bytes) = match property::get(api, kind, shaped, id, words) {
        Read::Fail(result) => return Ok(Answer::new(result)),
        Read::Unmeasured => return Err(Halt::Refused(Dinput8Case::OtherPropertyTarget.into())),
        Read::Buffer => (DI_OK, held.buffer().to_le_bytes().to_vec()),
        Read::AxisMode => (DI_OK, u32::from(!held.absolute().absent(Absent::Unset, absolute_default)).to_le_bytes().to_vec()),
        Read::Gain => (DI_OK, held.gain().to_le_bytes().to_vec()),
        Read::UserName => (S_FALSE, 0_u16.to_le_bytes().to_vec()),
        Read::Granularity(value) | Read::Scancode(value) => (DI_OK, value.to_le_bytes().to_vec()),
        Read::Range => (DI_OK, [i32::MIN.to_le_bytes(), i32::MAX.to_le_bytes()].concat()),
        Read::AppData(offset) => {
            let body = view.objects.identity(this.0).ok_or(Halt::Refused(Dinput8Case::NotDevice.into()))?;
            let value = view.app.get(Slot { device: body, offset }).to_le_bytes();
            (DI_OK, value.into_iter().take(if view.word == Word::Wide { 8 } else { 4 }).collect())
        }
        Read::KeyName(name) => {
            let mut field: Vec<u16> = name.encode_utf16().collect();
            field.resize(NAME_FIELD, 0);
            (DI_OK, field.into_iter().flat_map(u16::to_le_bytes).collect())
        }
    };
    view.guest.write(data, &bytes)?;
    Ok(Answer::new(result))
}

/// IDirectInputDevice8::SetProperty。
///
/// # Errors
///
/// 装置でないポインタと Windows で測っていない引数や値は拒む。読めない番地は access violation。
///
/// # 契約
/// - 後: 引数の誤りは [`property::set`] の値、軸の形式が 0 と 1 の他は DIERR_INVALIDPARAM、取得していれば DIERR_ACQUIRED。バッファの大きさは据えるたびに中身を捨てる。軸の形式はキーボードだと成功も S_FALSE @test(properties_read_back) @test(sake::guests dinputdata::the_default_host_matches_windows)
pub fn set_property<D: Desk>(mut view: View<'_, D>, (this, property, header): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let Asked { held, id, gear: kind, api, header: words } = asked(&mut view, this.0, property, header)?;
    let change = match property::set(api, kind, shape(view.formats, held)?, id, words) {
        Change::Fail(result) => return Ok(Answer::new(result)),
        Change::Unmeasured => return Err(Halt::Refused(Dinput8Case::OtherPropertyTarget.into())),
        change @ (Change::Buffer | Change::AxisMode | Change::Accept | Change::Gain | Change::Calibration | Change::AppData(_)) => change,
    };
    let value = u32::from_le_bytes(view.guest.read::<4>(header.wrapping_add(16))?);
    let front = front(&mut view, this.0)?;
    let result = match change {
        Change::Buffer => {
            let result = device(view.objects, this.0)?.set_buffer(front, value);
            if result == DI_OK {
                view.desk.close(held.feed());
                device(view.objects, this.0)?.listen(0);
            }
            result
        }
        Change::AxisMode => {
            if value > 1 {
                return Ok(Answer::new(DIERR_INVALIDPARAM));
            }
            let done = match kind {
                custom::Kind::Keyboard => S_FALSE,
                custom::Kind::Mouse => DI_OK,
            };
            device(view.objects, this.0)?.set_absolute(front, value == 0, done)
        }
        Change::AppData(offset) => {
            if device(view.objects, this.0)?.holds(front) {
                return Ok(Answer::new(DIERR_ACQUIRED));
            }
            let body = view.objects.identity(this.0).ok_or(Halt::Refused(Dinput8Case::NotDevice.into()))?;
            let app = match view.word {
                Word::Narrow => u64::from(value),
                Word::Wide => u64::from_le_bytes(view.guest.read::<8>(header.wrapping_add(16))?),
            };
            view.app.set(Slot { device: body, offset }, app);
            DI_OK
        }
        Change::Calibration if value > 1 => return Ok(Answer::new(DIERR_INVALIDPARAM)),
        Change::Calibration => return Err(Halt::Refused(Dinput8Case::OtherPropertyValue.into())),
        Change::Accept | Change::Gain => {
            if value > FFGAIN_MAX || device(view.objects, this.0)?.holds(front) {
                return Err(Halt::Refused(Dinput8Case::OtherPropertyValue.into()));
            }
            if change == Change::Gain {
                device(view.objects, this.0)?.set_gain(value);
            }
            DI_OK
        }
        Change::Fail(result) => result,
        Change::Unmeasured => return Err(Halt::Refused(Dinput8Case::OtherPropertyTarget.into())),
    };
    Ok(if result == DI_OK { done() } else { Answer::new(result) })
}
