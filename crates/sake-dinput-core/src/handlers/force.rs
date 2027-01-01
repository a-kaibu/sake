//! 力の返りの方法と、装置と一覧の Initialize・GetDeviceStatus・FindDevice。値の規則は [`sake_input_core::dinput::force`]。

use sake_input_core::dinput::edition::{self, Records};
use sake_winapi::encoding::Encoding;
use sake_input_core::dinput::force::{self, Callback, DIERR_DEVICENOTREG};
use sake_input_core::dinput::property::DIERR_UNSUPPORTED;
use sake_winapi::args::{ComObject, DataLength, Flags, Hinstance, Revision};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Desk, E_POINTER, View, api, device, front, gear, same_face};
use crate::cases::Dinput8Case;
use crate::create::version_failure;
use crate::device::{DI_OK, DIERR_ACQUIRED, DIERR_INPUTLOST, DIERR_INVALIDPARAM, DIERR_NOTACQUIRED, Standing};
use crate::ids::{DeviceGuid, device_of};
use crate::object::{Edition, Face, Kind};

/// Initialize に渡したモジュールと版を確かめる (悪ければ失敗の値)。イメージでないモジュール (NULL を含む) は E_INVALIDARG、
/// イメージの中の基底でない番地は拒む。
fn refusal<D: Desk>(view: &View<'_, D>, instance: u32, version: u32, edition: Edition) -> Result<Result<(), u32>, Halt> {
    match view.desk.image_of(instance) {
        None => Ok(Err(DIERR_INVALIDPARAM)),
        Some(base) if base == instance => Ok(match version_failure(edition, version) {
            Some(failure) => Err(failure),
            None => Ok(()),
        }),
        Some(_) => Err(Halt::Refused(Dinput8Case::OtherInstance.into())),
    }
}

/// `at` の GUID が指すのがシステムのキーボードかマウスか。そうでなければ呼び出しの答え (NULL は E_POINTER、登録の無い装置は
/// DIERR_DEVICENOTREG)。システムのキーボードとマウスの他の決まった装置は拒む。
fn system_device_refusal<D: Desk>(view: &mut View<'_, D>, at: Va) -> Result<Result<(), Answer>, Halt> {
    if at.get() == 0 {
        return Ok(Err(Answer::new(E_POINTER)));
    }
    match device_of(view.guest.read::<16>(at)?) {
        DeviceGuid::Keyboard(_) | DeviceGuid::Mouse(_) => Ok(Ok(())),
        DeviceGuid::OtherSystem => Err(Halt::Refused(Dinput8Case::OtherDevice.into())),
        DeviceGuid::Unknown => Ok(Err(Answer::new(DIERR_DEVICENOTREG))),
    }
}

/// IDirectInput8 のポインタ `this` の世代。
fn input<D: Desk>(view: &View<'_, D>, this: u32) -> Result<Edition, Halt> {
    match view.objects.kind(this) {
        Some(Kind::Input(edition)) => Ok(edition),
        Some(Kind::Device(..)) | None => Err(Halt::Refused(Dinput8Case::NotInput.into())),
    }
}

/// IDirectInput8::GetDeviceStatus。
///
/// # Errors
///
/// IDirectInput8 でないポインタとシステムのキーボードとマウスの他の決まった装置は拒む。GUID を読めなければ access violation。
///
/// # 契約
/// - 後: NULL は E_POINTER、キーボードとマウスは DI_OK、登録の無い装置は DIERR_DEVICENOTREG @test(the_devices_are_known) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn get_device_status<D: Desk>(mut view: View<'_, D>, (this, at): (ComObject, Va)) -> Result<Answer, Halt> {
    input(&view, this.0)?;
    Ok(match system_device_refusal(&mut view, at)? {
        Ok(()) => Answer::new(DI_OK),
        Err(answer) => answer,
    })
}

/// IDirectInput8::Initialize。
///
/// # Errors
///
/// IDirectInput8 でないポインタと、イメージの中の基底でないモジュールは拒む。
///
/// # 契約
/// - 後: モジュールか版が悪ければその失敗の値、他は DI_OK (何も変えない) @test(a_module_and_version_are_checked) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn initialize<D: Desk>(view: View<'_, D>, (this, instance, version): (ComObject, Hinstance, Revision)) -> Result<Answer, Halt> {
    let edition = input(&view, this.0)?;
    Ok(Answer::new(match refusal(&view, instance.0, version.0, edition)? {
        Ok(()) => DI_OK,
        Err(failure) => failure,
    }))
}

/// IDirectInput8::FindDevice — 名前で探せる装置 (ジョイスティック) は無い。
///
/// # Errors
///
/// IDirectInput8 でないポインタと NULL の種類の GUID は拒む。
///
/// # 契約
/// - 後: 出力先が NULL なら E_POINTER、名前が NULL なら DIERR_INVALIDPARAM、他は DIERR_DEVICENOTREG (出力先は変えない) @test(the_devices_are_known) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn find_device<D: Desk>(view: View<'_, D>, (this, class, name, found): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    input(&view, this.0)?;
    if class.get() == 0 {
        return Err(Halt::Refused(Dinput8Case::NullInterfaceOut.into()));
    }
    let answer = if found.get() == 0 {
        E_POINTER
    } else if name.get() == 0 {
        DIERR_INVALIDPARAM
    } else {
        DIERR_DEVICENOTREG
    };
    Ok(Answer::new(answer))
}

/// IDirectInputDevice8::Initialize。
///
/// # Errors
///
/// 装置でないポインタ、イメージの中の基底でないモジュール、システムのキーボードとマウスの他の決まった装置は拒む。GUID を
/// 読めなければ access violation。
///
/// # 契約
/// - 後: モジュールか版が悪ければその失敗の値、GUID が NULL なら E_POINTER、登録の無い装置は DIERR_DEVICENOTREG、取得していれば DIERR_ACQUIRED、他は DI_OK (装置は作ったときのまま) @test(a_module_and_version_are_checked) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn initialize_device<D: Desk>(mut view: View<'_, D>, (this, instance, version, at): (ComObject, Hinstance, Revision, Va)) -> Result<Answer, Halt> {
    let (edition, _) = gear(view.objects, this.0)?;
    if let Err(failure) = refusal(&view, instance.0, version.0, edition)? {
        return Ok(Answer::new(failure));
    }
    if let Err(answer) = system_device_refusal(&mut view, at)? {
        return Ok(answer);
    }
    let front = front(&mut view, this.0)?;
    Ok(Answer::new(match device(view.objects, this.0)?.standing(front) {
        Standing::Acquired { .. } => DIERR_ACQUIRED,
        Standing::Idle | Standing::Lost => DI_OK,
    }))
}

/// 装置のポインタを確かめて、値 `answer` を返す。
fn answered<D: Desk>(view: &mut View<'_, D>, this: u32, answer: u32) -> Result<Answer, Halt> {
    device(view.objects, this)?;
    Ok(Answer::new(answer))
}

/// 呼び出し側の関数の番地。
const fn callback(at: Va) -> Callback {
    if at.get() == 0 { Callback::Null } else { Callback::Given }
}

/// IDirectInputDevice8::EnumEffects — 効果は無いので呼び出し側の関数は呼ばない。
///
/// # Errors
///
/// 装置でないポインタは拒む。
///
/// # 契約
/// - 後: [`force::enumerate`] の答え (種類はどの値でもよい) @test(an_effect_call_needs_a_device) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn enum_effects<D: Desk>(mut view: View<'_, D>, (this, each, _context, _kind): (ComObject, Va, Va, Flags)) -> Result<Answer, Halt> {
    answered(&mut view, this.0, force::enumerate(callback(each), 0))
}

/// IDirectInputDevice8::EnumCreatedEffectObjects。
///
/// # Errors
///
/// 装置でないポインタは拒む。
///
/// # 契約
/// - 後: [`force::enumerate`] の答え @test(an_effect_call_needs_a_device) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn enum_created_effects<D: Desk>(mut view: View<'_, D>, (this, each, _context, flags): (ComObject, Va, Va, Flags)) -> Result<Answer, Halt> {
    answered(&mut view, this.0, force::enumerate(callback(each), flags.0))
}

/// IDirectInputDevice8::GetEffectInfo。
///
/// # Errors
///
/// 装置でないポインタと NULL の GUID は拒む。大きさを読めなければ access violation。
///
/// # 契約
/// - 後: 構造体が NULL なら E_POINTER、他は [`force::effect_info`] の答え (構造体は変えない) @test(an_effect_call_needs_a_device) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn get_effect_info<D: Desk>(mut view: View<'_, D>, (this, info, effect): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    device(view.objects, this.0)?;
    if info.get() == 0 {
        return Ok(Answer::new(E_POINTER));
    }
    if effect.get() == 0 {
        return Err(Halt::Refused(Dinput8Case::NullInterfaceOut.into()));
    }
    let text = match same_face(view.objects, this.0) {
        Face::Wide => Encoding::Wide,
        Face::Ansi | Face::Unknown => Encoding::Ansi,
    };
    let size = u32::from_le_bytes(view.guest.read::<4>(info)?);
    Ok(Answer::new(force::effect_info(text, size)))
}

/// 出力先に `zero` を書いて E_NOTIMPL を返す。出力先が NULL なら E_POINTER。
fn unimplemented_out<D: Desk>(view: &mut View<'_, D>, out: Va, zero: &[u8]) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(E_POINTER));
    }
    view.guest.write(out, zero)?;
    Ok(Answer::new(DIERR_UNSUPPORTED))
}

/// IDirectInputDevice8::CreateEffect — 効果を作れない。
///
/// # Errors
///
/// 装置でないポインタと集約は拒む。出力先に書けなければ access violation。
///
/// # 契約
/// - 後: 出力先が NULL なら E_POINTER、他は NULL を書いて E_NOTIMPL @test(an_effect_call_needs_a_device) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn create_effect<D: Desk>(mut view: View<'_, D>, (this, _effect, _parameters, out, outer): (ComObject, Va, Va, Va, ComObject)) -> Result<Answer, Halt> {
    device(view.objects, this.0)?;
    if outer.0 != 0 {
        return Err(Halt::Refused(Dinput8Case::Aggregated.into()));
    }
    let null = view.word.address(0);
    unimplemented_out(&mut view, out, &null)
}

/// IDirectInputDevice8::GetForceFeedbackState。
///
/// # Errors
///
/// 装置でないポインタは拒む。出力先に書けなければ access violation。
///
/// # 契約
/// - 後: 出力先が NULL なら E_POINTER、他は 0 を書いて E_NOTIMPL @test(an_effect_call_needs_a_device) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn get_force_state<D: Desk>(mut view: View<'_, D>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    device(view.objects, this.0)?;
    unimplemented_out(&mut view, out, &[0; 4])
}

/// IDirectInputDevice8::SendForceFeedbackCommand。
///
/// # Errors
///
/// 装置でないポインタは拒む。
///
/// # 契約
/// - 後: [`force::command`] の答え @test(an_effect_call_needs_a_device) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn send_force_command<D: Desk>(mut view: View<'_, D>, (this, flags): (ComObject, Flags)) -> Result<Answer, Halt> {
    answered(&mut view, this.0, force::command(flags.0))
}

/// IDirectInputDevice8::Escape。
///
/// # Errors
///
/// 装置でないポインタは拒む。大きさを読めなければ access violation。
///
/// # 契約
/// - 後: NULL は E_POINTER、他は [`force::escape`] の答え @test(an_effect_call_needs_a_device) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn escape<D: Desk>(mut view: View<'_, D>, (this, request): (ComObject, Va)) -> Result<Answer, Halt> {
    device(view.objects, this.0)?;
    if request.get() == 0 {
        return Ok(Answer::new(E_POINTER));
    }
    let size = u32::from_le_bytes(view.guest.read::<4>(request)?);
    Ok(Answer::new(force::escape(super::format::sizes(view.word), size)))
}

/// IDirectInputDevice8::SendDeviceData — 装置は出力を持たない。
///
/// # Errors
///
/// 装置でないポインタと、取得している装置で数の番地が NULL のときは拒む。数を書けなければ access violation。
///
/// # 契約
/// - 後: 記録の大きさが世代のもの ([`edition::records`]) でなければ何もせず DI_OK。取得していなければ GetDeviceState と同じ失敗。取得していれば数に 0 を書いて E_NOTIMPL @test(an_effect_call_needs_a_device) @test(sake::guests dinputmethods::the_default_host_matches_windows)
pub fn send_device_data<D: Desk>(mut view: View<'_, D>, (this, object, _data, count, _flags): (ComObject, DataLength, Va, Va, Flags)) -> Result<Answer, Halt> {
    let (edition, _) = gear(view.objects, this.0)?;
    let front = front(&mut view, this.0)?;
    let standing = device(view.objects, this.0)?.standing(front);
    match edition::records(api(edition), object.0, super::format::sizes(view.word)) {
        Records::Write(_) => {}
        Records::Ignore | Records::Refuse => return Ok(Answer::new(DI_OK)),
    }
    match standing {
        Standing::Idle => return Ok(Answer::new(DIERR_NOTACQUIRED)),
        Standing::Lost => return Ok(Answer::new(DIERR_INPUTLOST)),
        Standing::Acquired { .. } => {}
    }
    if count.get() == 0 {
        return Err(Halt::Refused(Dinput8Case::NullInterfaceOut.into()));
    }
    view.guest.write(count, &[0; 4])?;
    Ok(Answer::new(DIERR_UNSUPPORTED))
}
