//! EnumDevices・GetDeviceInfo・EnumObjects・GetObjectInfo。並びと中身は [`sake_input_core::dinput::objects`]、ここは引数を
//! 読み、呼び返しの列を組み、構造体を書く。

use super::api::{asked_size, device, edition, gear, gear_kind, same_face, shape};
use super::cases::Dinput8Case;
use super::create::error_after_enumeration;
use super::device::{DIERR_INVALIDPARAM, DI_OK};
use super::object::{Edition, Face, Kind};
use super::Dinput8;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags, Param, ValueType};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::series::{self, OnZero};
use sake_input_core::dinput::custom;
use sake_input_core::dinput::objects::{self, Enumeration, Filter, Form, Request, Wanted};

/// 呼ばれた装置のポインタ `this` の文字の形と世代。
fn form(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Form, End> {
    Ok(Form { classic: edition(ctx, api, this)? == Edition::Classic, wide: same_face(ctx, this) == Face::Wide })
}

/// IDirectInput8::EnumDevices — 選ばれた装置で順に呼び返しを呼ぶ。sake の機械にはゲームコントローラーがつながっていない。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタ、[`objects::enumerate`] の測っていない種類なら `End`
/// - 後: 呼び返しが NULL か知らない旗か種類なら DIERR_INVALIDPARAM で最後のエラーは変えない。他は最後のエラーを [`error_after_enumeration`] にして、装置の DIDEVICEINSTANCE で呼び返しを呼び、呼び返しが FALSE を返せば止める。結果は DI_OK @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputobjects::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, ValueType, Va, Param, Flags)) -> Result<Reply, End>)]
pub(crate) fn enum_devices(ctx: &mut Ctx<'_, '_, Dinput8>, (this, kind, callback, context, flags): (ComObject, ValueType, Va, Param, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::EnumDevices";
    let Some(Kind::Input(edition)) = ctx.dll().objects.kind(this.0) else {
        return Err(unsupported(API, Dinput8Case::NotInput));
    };
    if callback.get() == 0 {
        return Ok(Reply::Return(DIERR_INVALIDPARAM));
    }
    let form = Form { classic: edition == Edition::Classic, wide: same_face(ctx, this.0) == Face::Wide };
    let listed = match objects::enumerate(Request { kind: kind.0, flags: flags.0 }, form.classic) {
        Enumeration::Invalid => return Ok(Reply::Return(DIERR_INVALIDPARAM)),
        Enumeration::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherEnumeration)),
        Enumeration::Devices(listed) => listed,
    };
    let size = if form.wide { 0x44C } else { 0x244 };
    let mut calls = Vec::new();
    for each in listed {
        calls.push(vec![Arg::Block(objects::instance(each, form, size)), Arg::Value(context.0)]);
    }
    ctx.set_last_error(error_after_enumeration(edition))?;
    Ok(series::each(callback, calls, OnZero::Stop, DI_OK))
}

/// 呼び出し側の構造体を書く装置の関数の、装置の側の様子。
struct Asked {
    gear: custom::Kind,
    form: Form,
    size: u32,
}

/// 装置 `this` の構造体を書く先 `out` を確かめ、装置の種類・文字の形・dwSize を読む。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。読めない番地なら access violation
/// - 後: `out` が NULL なら E_POINTER、`accepts` の受け取れない dwSize は DIERR_INVALIDPARAM の答え @test(sake::guests dinputobjects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, (u32, Va), fn(u32, bool) -> bool) -> Result<Result<Asked, Reply>, End>)]
fn asked(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, (this, out): (u32, Va), accepts: fn(u32, bool) -> bool) -> Result<Result<Asked, Reply>, End> {
    let gear = gear_kind(gear(ctx, api, this)?);
    let form = form(ctx, api, this)?;
    Ok(match asked_size(ctx, out)? {
        Ok(size) if accepts(size, form.wide) => Ok(Asked { gear, form, size }),
        Ok(_) => Err(Reply::Return(DIERR_INVALIDPARAM)),
        Err(reply) => Err(reply),
    })
}

/// IDirectInputDevice8::GetDeviceInfo — 装置の DIDEVICEINSTANCE。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。構造体を読み書きできなければ access violation
/// - 後: NULL は E_POINTER、受け取れない dwSize ([`objects::instance_size`]) は DIERR_INVALIDPARAM で何も書かない。他は dwSize の長さを書いて DI_OK。最後のエラーは変えない @test(sake::guests dinputobjects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_device_info(ctx: &mut Ctx<'_, '_, Dinput8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetDeviceInfo";
    let instance = device(ctx, API, this.0)?.instance();
    let Asked { gear, form, size } = match asked(ctx, API, (this.0, out), objects::instance_size)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let bytes = objects::instance(objects::Listed { gear, instance }, form, size);
    Ok(match ctx.write_or_raise(out, &bytes)? {
        Ok(()) => Reply::Return(DI_OK),
        Err(reply) => reply,
    })
}

/// IDirectInputDevice8::EnumObjects — 装置のオブジェクトで順に呼び返しを呼ぶ。
///
/// # 契約
/// - 拒む: 装置でないポインタ、[`objects::filter`] の測っていない旗なら `End`
/// - 後: 呼び返しが NULL か使えない旗なら DIERR_INVALIDPARAM。他は旗に当たるオブジェクトの DIDEVICEOBJECTINSTANCE で順に呼び返しを呼び、FALSE で止める。結果は DI_OK で、最後のエラーは変えない @test(sake::guests dinputobjects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, Param, Flags)) -> Result<Reply, End>)]
pub(crate) fn enum_objects(ctx: &mut Ctx<'_, '_, Dinput8>, (this, callback, context, flags): (ComObject, Va, Param, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::EnumObjects";
    let gear = gear_kind(gear(ctx, API, this.0)?);
    let form = form(ctx, API, this.0)?;
    if callback.get() == 0 {
        return Ok(Reply::Return(DIERR_INVALIDPARAM));
    }
    let kinds = match objects::filter(flags.0) {
        Filter::Invalid => return Ok(Reply::Return(DIERR_INVALIDPARAM)),
        Filter::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherObjectFilter)),
        Filter::Nothing => return Ok(Reply::Return(DI_OK)),
        Filter::Kinds(kinds) => kinds,
    };
    let size = if form.wide { 0x240 } else { 0x13C };
    let mut calls = Vec::new();
    for object in objects::objects(gear, form.classic) {
        if objects::matches(&object, kinds) {
            calls.push(vec![Arg::Block(objects::record(&object, form.wide, size)), Arg::Value(context.0)]);
        }
    }
    Ok(series::each(callback, calls, OnZero::Stop, DI_OK))
}

/// IDirectInputDevice8::GetObjectInfo — 置き場か dwType で指したオブジェクトの DIDEVICEOBJECTINSTANCE。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。構造体を読み書きできなければ access violation
/// - 後: NULL は E_POINTER、受け取れない dwSize ([`objects::object_size`]) は DIERR_INVALIDPARAM、指すものが無ければ [`objects::find`] の値で、どれも何も書かない。他は dwSize の長さを書いて DI_OK。最後のエラーは変えない @test(sake::guests dinputobjects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, ValueType, ValueType)) -> Result<Reply, End>)]
pub(crate) fn get_object_info(ctx: &mut Ctx<'_, '_, Dinput8>, (this, out, object, how): (ComObject, Va, ValueType, ValueType)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetObjectInfo";
    let held = *device(ctx, API, this.0)?;
    let Asked { gear, form, size } = match asked(ctx, API, (this.0, out), objects::object_size)? {
        Ok(asked) => asked,
        Err(reply) => return Ok(reply),
    };
    let shape = shape(ctx, held)?;
    let found = objects::find(&objects::objects(gear, form.classic), shape, Wanted { object: object.0, how: how.0 });
    let found = match found {
        Ok(found) => found,
        Err(result) => return Ok(Reply::Return(result)),
    };
    Ok(match ctx.write_or_raise(out, &objects::record(&found, form.wide, size))? {
        Ok(()) => Reply::Return(DI_OK),
        Err(reply) => reply,
    })
}
