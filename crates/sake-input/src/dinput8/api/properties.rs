//! GetProperty と SetProperty。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use super::super::Dinput8;
use super::super::device::{DI_OK, DIERR_ACQUIRED, DIERR_INVALIDPARAM, Device, S_FALSE};
use sake_input_core::dinput::layout::Layout;
use sake_input_core::dinput::custom::{self};
use sake_input_core::dinput::property;
use sake_input_core::dinput::property::{Answer, Change, Header as PropertyHeader};
use sake_input_core::dinput::queue::Shape;
use super::super::appdata::Slot;
use sake_num::{Absent, OrAbsent};
use super::super::object::Gear;
use super::super::needs;
use super::*;

/// 装置の据えた形式。据えていなければ `None`。
pub(crate) fn shape(ctx: &Ctx<'_, '_, Dinput8>, held: Device) -> Result<Option<Shape>, End> {
    let Some(layout) = held.format() else { return Ok(None) };
    let custom = match layout {
        Layout::Custom { number, .. } => Some(ctx.dll().formats.get(host_len(number)).copied().ok_or(state("DirectInput のデータの形式の表に番号が無い"))?),
        Layout::Keyboard | Layout::Mouse | Layout::Axis(..) | Layout::Nothing => None,
    };
    Ok(Some(Shape::new(layout, custom)))
}

/// プロパティの引数を読んだもの。
pub(super) struct Asked {
    pub(super) held: Device,
    pub(super) id: u32,
    pub(super) gear: custom::Kind,
    pub(super) header: PropertyHeader,
}

/// プロパティの引数を読む。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。読めない番地なら access violation
/// - 後: 装置・プロパティの番号・DIPROPHEADER の四つの語 @test(sake::guests dinputproperty::the_default_host_matches_windows)
pub(super) fn asked(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32, property: Va, header: Va) -> Result<Result<Asked, Reply>, End> {
    let held = *device(ctx, api, this)?;
    let [size, header_size, object, how] = match ctx.read_or_raise::<[u32; 4]>(header)? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    let gear = match gear(ctx, api, this)? {
        Gear::Keyboard => custom::Kind::Keyboard,
        Gear::Mouse(_) => custom::Kind::Mouse,
    };
    Ok(Ok(Asked { held, id: property.get(), gear, header: PropertyHeader { size, header_size, object, how } }))
}

/// 名前の欄の長さ (WCHAR)。
pub(super) const NAME_FIELD: usize = 260;

/// IDirectInputDevice8::GetProperty。
///
/// # 契約
/// - 拒む: [`asked`] の拒むものと、Windows で測っていない引数は `End`
/// - 後: 引数の誤りは [`property::get`] の値。他は dwData か範囲か名前を書いて返す値 @test(sake::guests dinputproperty::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_property(ctx: &mut Ctx<'_, '_, Dinput8>, (this, property, header): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetProperty";
    let Asked { held, id, gear, header: words } = match asked(ctx, API, this.0, property, header)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let data = header.wrapping_add(16);
    let answer = property::get(core_api(ctx, API, this.0)?, gear, shape(ctx, held)?, id, words);
    let (result, bytes) = match answer {
        Answer::Fail(result) => return Ok(Reply::Return(result)),
        Answer::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherPropertyTarget)),
        Answer::Buffer => (DI_OK, held.buffer().to_le_bytes().to_vec()),
        Answer::AxisMode => {
            let absolute = held.absolute().absent(Absent::Unset, shape(ctx, held)?.is_some_and(|shape| shape.is_absolute()));
            (DI_OK, u32::from(!absolute).to_le_bytes().to_vec())
        }
        Answer::Gain => (DI_OK, held.gain().to_le_bytes().to_vec()),
        Answer::UserName => (S_FALSE, 0_u16.to_le_bytes().to_vec()),
        Answer::Granularity(value) | Answer::Scancode(value) => (DI_OK, value.to_le_bytes().to_vec()),
        Answer::Range => (DI_OK, [i32::MIN.to_le_bytes(), i32::MAX.to_le_bytes()].concat()),
        Answer::AppData(offset) => (DI_OK, ctx.dll().app.get(Slot { device: identity(ctx, API, this.0)?, offset }).to_le_bytes().to_vec()),
        Answer::KeyName(name) => {
            let mut field: Vec<u16> = name.encode_utf16().collect();
            field.resize(NAME_FIELD, 0);
            (DI_OK, field.into_iter().flat_map(u16::to_le_bytes).collect())
        }
    };
    Ok(match ctx.write_or_raise(data, &bytes)? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// IDirectInputDevice8::SetProperty。
///
/// # 契約
/// - 拒む: [`asked`] の拒むものと、Windows で測っていない引数や値は `End`
/// - 後: 引数の誤りは [`property::set`] の値、軸の形式が 0 と 1 の他は DIERR_INVALIDPARAM、取得していれば DIERR_ACQUIRED。バッファの大きさは据えるたびに中身を捨てる。軸の形式はキーボードだと成功も S_FALSE @test(sake::guests dinputdata::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn set_property(ctx: &mut Ctx<'_, '_, Dinput8>, (this, property, header): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SetProperty";
    let Asked { held, id, gear: kind, header: words } = match asked(ctx, API, this.0, property, header)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let change = match property::set(core_api(ctx, API, this.0)?, kind, shape(ctx, held)?, id, words) {
        Change::Fail(result) => return Ok(Reply::Return(result)),
        Change::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherPropertyTarget)),
        change @ (Change::Buffer | Change::AxisMode | Change::Accept | Change::Gain | Change::Calibration | Change::AppData(_)) => change,
    };
    let value = match ctx.read_or_raise::<u32>(header.wrapping_add(16))? {
        Ok(value) => value,
        Err(reply) => return Ok(reply),
    };
    let front = front(ctx, API, this.0)?;
    let result = match change {
        Change::Buffer => {
            let result = device(ctx, API, this.0)?.set_buffer(front, value);
            if result == DI_OK {
                needs::close(ctx, held.feed());
                device(ctx, API, this.0)?.listen(0);
            }
            result
        }
        Change::AxisMode => {
            if value > 1 {
                return Ok(Reply::Return(DIERR_INVALIDPARAM));
            }
            let done = match kind {
                custom::Kind::Keyboard => S_FALSE,
                custom::Kind::Mouse => DI_OK,
            };
            device(ctx, API, this.0)?.set_absolute(front, value == 0, done)
        }
        Change::AppData(offset) => {
            if device(ctx, API, this.0)?.holds(front) {
                return Ok(Reply::Return(DIERR_ACQUIRED));
            }
            let slot = Slot { device: identity(ctx, API, this.0)?, offset };
            ctx.dll_mut().app.set(slot, value);
            DI_OK
        }
        Change::Calibration if value > 1 => return Ok(Reply::Return(DIERR_INVALIDPARAM)),
        Change::Calibration => return Err(unsupported(API, Dinput8Case::OtherPropertyValue)),
        Change::Accept | Change::Gain => {
            if value > FFGAIN_MAX || device(ctx, API, this.0)?.holds(front) {
                return Err(unsupported(API, Dinput8Case::OtherPropertyValue));
            }
            if change == Change::Gain {
                device(ctx, API, this.0)?.set_gain(value);
            }
            DI_OK
        }
        Change::Fail(result) => result,
        Change::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherPropertyTarget)),
    };
    Ok(Reply::Return(result))
}

/// 力の強さ・死角・飽和の最大。
pub(super) const FFGAIN_MAX: u32 = 10_000;
