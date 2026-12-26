//! 力の返りの方法と、装置と一覧の Initialize・GetDeviceStatus・FindDevice。値の規則は [`sake_input_core::dinput::force`]、ここは
//! ゲストのメモリを読み書きする。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Flags, Hinstance, Revision};
use sake::win::ctx::Ctx;
use sake_input_core::dinput::edition::{self, Records};
use sake_input_core::dinput::force::{self, Callback, DIERR_DEVICENOTREG, E_POINTER, Text};

use super::Dinput8;
use super::api::{core_api, device, edition, front, same_face};
use super::cases::Dinput8Case;
use super::create::version_failure;
use super::device::{DI_OK, DIERR_ACQUIRED, DIERR_INPUTLOST, DIERR_INVALIDPARAM, DIERR_NOTACQUIRED, Standing};
use super::ids::{DeviceGuid, device_of};
use super::object::{Edition, Face, Kind};

/// Initialize に渡したモジュールと版を確かめる (悪ければ失敗の値)。
///
/// # 契約
/// - 拒む: 読み込んだイメージの中の基底でない番地なら `End`
/// - 後: イメージでないモジュール (NULL を含む) は E_INVALIDARG、版は作るときと同じ [`version_failure`] @test(sake::guests dinputmethods::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
fn refusal(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, instance: u32, version: u32, edition: Edition) -> Result<Result<(), u32>, End> {
    match ctx.core().guest_image_at(instance).map(|(base, _, _)| base) {
        None => Ok(Err(DIERR_INVALIDPARAM)),
        Some(base) if base == instance => Ok(match version_failure(edition, version) {
            Some(failure) => Err(failure),
            None => Ok(()),
        }),
        Some(_) => Err(unsupported(api, Dinput8Case::OtherInstance)),
    }
}

/// `at` の GUID が指すのがシステムのキーボードかマウスか。そうでなければ呼び出しの答え (NULL は E_POINTER、登録の無い装置は
/// DIERR_DEVICENOTREG、読めなければ access violation)。
///
/// # 契約
/// - 拒む: システムのキーボードとマウスの他の決まった装置なら `End`
/// - 後: キーボードとマウスは `Ok`、他はその答え @test(sake::guests dinputmethods::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの番地と GUID はどの値でも (読むだけ)
fn system_device_refusal(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, at: Va) -> Result<Result<(), Reply>, End> {
    if at.get() == 0 {
        return Ok(Err(Reply::Return(E_POINTER)));
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(at)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(Err(reply)),
    };
    match device_of(wanted) {
        DeviceGuid::Keyboard(_) | DeviceGuid::Mouse(_) => Ok(Ok(())),
        DeviceGuid::OtherSystem => Err(unsupported(api, Dinput8Case::OtherDevice)),
        DeviceGuid::Unknown => Ok(Err(Reply::Return(DIERR_DEVICENOTREG))),
    }
}

/// IDirectInput8 のポインタ `this` の世代。
fn input(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Edition, End> {
    match ctx.dll().objects.kind(this) {
        Some(Kind::Input(edition)) => Ok(edition),
        Some(Kind::Device(..)) | None => Err(unsupported(api, Dinput8Case::NotInput)),
    }
}

/// IDirectInput8::GetDeviceStatus。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタ、システムのキーボードとマウスの他の決まった装置なら `End`。GUID を読めなければ access violation
/// - 後: NULL は E_POINTER、キーボードとマウスは DI_OK、登録の無い装置は DIERR_DEVICENOTREG @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (読むだけ)
pub(crate) fn get_device_status(ctx: &mut Ctx<'_, '_, Dinput8>, (this, at): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::GetDeviceStatus";
    input(ctx, API, this.0)?;
    Ok(match system_device_refusal(ctx, API, at)? {
        Ok(()) => Reply::Return(DI_OK),
        Err(reply) => reply,
    })
}

/// IDirectInput8::Initialize。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタと、[`refusal`] の拒むモジュールなら `End`
/// - 後: モジュールか版が悪ければその失敗の値、他は DI_OK (何も変えない) @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
pub(crate) fn initialize(ctx: &mut Ctx<'_, '_, Dinput8>, (this, instance, version): (ComObject, Hinstance, Revision)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::Initialize";
    let edition = input(ctx, API, this.0)?;
    Ok(Reply::Return(match refusal(ctx, API, instance.0, version.0, edition)? {
        Ok(()) => DI_OK,
        Err(failure) => failure,
    }))
}

/// IDirectInput8::FindDevice — 名前で探せる装置 (ジョイスティック) は無い。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタ、NULL の種類の GUID なら `End`
/// - 後: 出力先が NULL なら E_POINTER、名前が NULL なら DIERR_INVALIDPARAM、他は DIERR_DEVICENOTREG (出力先は変えない) @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
pub(crate) fn find_device(ctx: &mut Ctx<'_, '_, Dinput8>, (this, class, name, found): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::FindDevice";
    input(ctx, API, this.0)?;
    if class.get() == 0 {
        return Err(unsupported(API, Dinput8Case::NullInterfaceOut));
    }
    let answer = if found.get() == 0 {
        E_POINTER
    } else if name.get() == 0 {
        DIERR_INVALIDPARAM
    } else {
        DIERR_DEVICENOTREG
    };
    Ok(Reply::Return(answer))
}

/// IDirectInputDevice8::Initialize。
///
/// # 契約
/// - 拒む: 装置でないポインタ、[`refusal`] の拒むモジュール、システムのキーボードとマウスの他の決まった装置なら `End`。GUID を読めなければ access violation
/// - 後: モジュールか版が悪ければその失敗の値、GUID が NULL なら E_POINTER、登録の無い装置は DIERR_DEVICENOTREG、取得していれば DIERR_ACQUIRED、他は DI_OK (装置は作ったときのまま) @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (読むだけ)
pub(crate) fn initialize_device(ctx: &mut Ctx<'_, '_, Dinput8>, (this, instance, version, at): (ComObject, Hinstance, Revision, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::Initialize";
    let edition = edition(ctx, API, this.0)?;
    if let Err(failure) = refusal(ctx, API, instance.0, version.0, edition)? {
        return Ok(Reply::Return(failure));
    }
    if let Err(reply) = system_device_refusal(ctx, API, at)? {
        return Ok(reply);
    }
    let front = front(ctx, API, this.0)?;
    Ok(Reply::Return(match device(ctx, API, this.0)?.standing(front) {
        Standing::Acquired { .. } => DIERR_ACQUIRED,
        Standing::Idle | Standing::Lost => DI_OK,
    }))
}

/// 装置のポインタを確かめて、値 `answer` を返す。
fn answered(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32, answer: u32) -> Result<Reply, End> {
    device(ctx, api, this)?;
    Ok(Reply::Return(answer))
}

/// 呼び出し側の関数の番地。
const fn callback(at: Va) -> Callback {
    if at.get() == 0 { Callback::Null } else { Callback::Given }
}

/// IDirectInputDevice8::EnumEffects — 効果は無いので呼び出し側の関数は呼ばない。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`force::enumerate`] の答え (種類はどの値でもよい) @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
pub(crate) fn enum_effects(ctx: &mut Ctx<'_, '_, Dinput8>, (this, each, _context, _kind): (ComObject, Va, Va, Flags)) -> Result<Reply, End> {
    answered(ctx, "IDirectInputDevice8::EnumEffects", this.0, force::enumerate(callback(each), 0))
}

/// IDirectInputDevice8::EnumCreatedEffectObjects。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`force::enumerate`] の答え @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
pub(crate) fn enum_created_effects(ctx: &mut Ctx<'_, '_, Dinput8>, (this, each, _context, flags): (ComObject, Va, Va, Flags)) -> Result<Reply, End> {
    answered(ctx, "IDirectInputDevice8::EnumCreatedEffectObjects", this.0, force::enumerate(callback(each), flags.0))
}

/// IDirectInputDevice8::GetEffectInfo。
///
/// # 契約
/// - 拒む: 装置でないポインタ、NULL の GUID なら `End`。大きさを読めなければ access violation
/// - 後: 構造体が NULL なら E_POINTER、他は [`force::effect_info`] の答え (構造体は変えない) @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (読むだけ)
pub(crate) fn get_effect_info(ctx: &mut Ctx<'_, '_, Dinput8>, (this, info, effect): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetEffectInfo";
    device(ctx, API, this.0)?;
    if info.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if effect.get() == 0 {
        return Err(unsupported(API, Dinput8Case::NullInterfaceOut));
    }
    let text = match same_face(ctx, this.0) {
        Face::Wide => Text::Wide,
        Face::Ansi | Face::Unknown => Text::Ansi,
    };
    Ok(match ctx.read_or_raise::<u32>(info)? {
        Ok(size) => Reply::Return(force::effect_info(text, size)),
        Err(reply) => reply,
    })
}

/// 出力先に 0 を書いて E_NOTIMPL を返す。出力先が NULL なら E_POINTER。
fn unimplemented_out(ctx: &mut Ctx<'_, '_, Dinput8>, out: Va) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    super::api::refused(ctx, out, sake_input_core::dinput::property::DIERR_UNSUPPORTED)
}

/// IDirectInputDevice8::CreateEffect — 効果を作れない。
///
/// # 契約
/// - 拒む: 装置でないポインタ、集約なら `End`。出力先に書けなければ access violation
/// - 後: 出力先が NULL なら E_POINTER、他は NULL を書いて E_NOTIMPL @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取るだけ)
pub(crate) fn create_effect(ctx: &mut Ctx<'_, '_, Dinput8>, (this, _effect, _parameters, out, outer): (ComObject, Va, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::CreateEffect";
    device(ctx, API, this.0)?;
    if outer.0 != 0 {
        return Err(unsupported(API, Dinput8Case::Aggregated));
    }
    unimplemented_out(ctx, out)
}

/// IDirectInputDevice8::GetForceFeedbackState。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 出力先が NULL なら E_POINTER、他は 0 を書いて E_NOTIMPL @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (書くだけ)
pub(crate) fn get_force_state(ctx: &mut Ctx<'_, '_, Dinput8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    device(ctx, "IDirectInputDevice8::GetForceFeedbackState", this.0)?;
    unimplemented_out(ctx, out)
}

/// IDirectInputDevice8::SendForceFeedbackCommand。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`force::command`] の答え @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
pub(crate) fn send_force_command(ctx: &mut Ctx<'_, '_, Dinput8>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    answered(ctx, "IDirectInputDevice8::SendForceFeedbackCommand", this.0, force::command(flags.0))
}

/// IDirectInputDevice8::Escape。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。大きさを読めなければ access violation
/// - 後: NULL は E_POINTER、他は [`force::escape`] の答え @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (読むだけ)
pub(crate) fn escape(ctx: &mut Ctx<'_, '_, Dinput8>, (this, request): (ComObject, Va)) -> Result<Reply, End> {
    device(ctx, "IDirectInputDevice8::Escape", this.0)?;
    if request.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    Ok(match ctx.read_or_raise::<u32>(request)? {
        Ok(size) => Reply::Return(force::escape(size)),
        Err(reply) => reply,
    })
}

/// IDirectInputDevice8::SendDeviceData — 装置は出力を持たない。
///
/// # 契約
/// - 拒む: 装置でないポインタ、取得している装置で数の番地が NULL なら `End`。数を書けなければ access violation
/// - 後: 記録の大きさが世代のもの ([`edition::records`]) でなければ何もせず DI_OK。取得していなければ GetDeviceState と同じ失敗。取得していれば数に 0 を書いて E_NOTIMPL @test(sake::guests dinputmethods::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取るだけ)
pub(crate) fn send_device_data(ctx: &mut Ctx<'_, '_, Dinput8>, (this, object, _data, count, _flags): (ComObject, DataLength, Va, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SendDeviceData";
    let api = core_api(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    let standing = device(ctx, API, this.0)?.standing(front);
    match edition::records(api, object.0) {
        Records::Write(_) => {}
        Records::Ignore | Records::Refuse => return Ok(Reply::Return(DI_OK)),
    }
    match standing {
        Standing::Idle => return Ok(Reply::Return(DIERR_NOTACQUIRED)),
        Standing::Lost => return Ok(Reply::Return(DIERR_INPUTLOST)),
        Standing::Acquired { .. } => {}
    }
    if count.get() == 0 {
        return Err(unsupported(API, Dinput8Case::NullInterfaceOut));
    }
    super::api::refused(ctx, count, sake_input_core::dinput::property::DIERR_UNSUPPORTED)
}
