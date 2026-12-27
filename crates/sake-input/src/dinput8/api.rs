//! dinput8 の関数の表 (`DirectInput8Create`) と、IDirectInput8・IDirectInputDevice8 の方法。
//!
//! 装置の取得の規則は [`super::device`]、参照の数とポインタは [`super::object`] にあり、ここはゲストのメモリと最後のエラーを扱う。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::{Reply, state};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, DataLength, Flags, Hinstance, Revision};
use crate::dinput8::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::Interface;
use sake::win::args::Hwnd;

use super::Dinput8;
use super::create::version_failure;
use super::device::{Before, DI_OK, DIERR_ACQUIRED, DIERR_INPUTLOST, DIERR_INVALIDPARAM, DIERR_NOTACQUIRED, Device, E_HANDLE, Front, LevelAnswer, S_FALSE, Standing, error_after_acquire, error_after_unacquire, level};
use super::ids::{DeviceGuid, device_of, wanted_face};
use sake_input_core::dinput::guids::KEY;
use sake_user32::Travel;
use sake_input_core::dinput::keyboard::{FORMAT_SIZE, Header, OBJECT_SIZE, header, is_key};
use sake_input_core::dinput::layout::{Layout, Place};
use sake_input_core::dinput::custom::{self, Assignment, Part, Value};
use sake_input_core::dinput::{caps, keyboard, mouse, property};
use sake_input_core::dinput::property::{Answer, Change, Header as PropertyHeader};
use sake_input_core::dinput::queue::{Buffer, DI_BUFFEROVERFLOW, Feed, Shape};
use sake_user32::input::feeds::{Alarm, Listener, Watch};
use super::appdata::Slot;
use sake_input_core::dinput::edition::{self, Api as Abi, Records};
use sake::win::ole32::shared::BodyId;
use sake::win::handles::{Handle, Object};
use sake_num::{Absent, OrAbsent};
use super::object::{Edition, Face, Gear, Kind};
use super::{needs, vtables};
use crate::dinput::vtables as classic;
use sake::win::ole32::shared::Dropped;

/// 緩衝していない装置の GetDeviceData の答え。
const DIERR_NOTBUFFERED: u32 = 0x8004_0207;
/// DIGDD_PEEK。
const DIGDD_PEEK: u32 = 1;
/// 実装している dinput8 の関数。
pub static APIS: [Api; 1] = [
    api!(Dinput8, "DirectInput8Create", direct_input8_create, loads Unmeasured),
];

/// E_POINTER。
pub(crate) const E_POINTER: u32 = 0x8000_4003;
/// HRESULT_FROM_WIN32(ERROR_ARITHMETIC_OVERFLOW)。大きすぎる状態の形式の答え。
const ARITHMETIC_OVERFLOW: u32 = 0x8007_0216;
/// 受けることを確かめた一番大きい状態のバイト数と、桁あふれになると確かめた一番小さいバイト数 (guest/dinputformat.golden)。
const MEASURED_STATE: u32 = 0x1_0000;
const OVERFLOWING_STATE: u32 = 0x7FFF_FFFC;
/// E_NOINTERFACE。
pub(crate) const E_NOINTERFACE: u32 = 0x8000_4002;
/// DIERR_DEVICENOTREG。
const DIERR_DEVICENOTREG: u32 = 0x8004_0154;

/// `kind` のオブジェクトの `face` の仮想関数の表。
const fn interface(kind: Kind, face: Face) -> &'static Interface {
    match (kind, face) {
        (Kind::Input(Edition::Eight), Face::Ansi) => &vtables::IDIRECTINPUT8A,
        (Kind::Input(Edition::Eight), Face::Wide) => &vtables::IDIRECTINPUT8W,
        (Kind::Input(Edition::Eight), Face::Unknown) => &vtables::IDIRECTINPUT8_UNKNOWN,
        (Kind::Device(Edition::Eight, _, _), Face::Ansi) => &vtables::IDIRECTINPUTDEVICE8A,
        (Kind::Device(Edition::Eight, _, _), Face::Wide) => &vtables::IDIRECTINPUTDEVICE8W,
        (Kind::Device(Edition::Eight, _, _), Face::Unknown) => &vtables::IDIRECTINPUTDEVICE8_UNKNOWN,
        (Kind::Input(Edition::Classic), Face::Ansi) => &classic::IDIRECTINPUTA,
        (Kind::Input(Edition::Classic), Face::Wide) => &classic::IDIRECTINPUTW,
        (Kind::Input(Edition::Classic), Face::Unknown) => &classic::IDIRECTINPUT_UNKNOWN,
        (Kind::Device(Edition::Classic, _, _), Face::Ansi) => &classic::IDIRECTINPUTDEVICEA,
        (Kind::Device(Edition::Classic, _, _), Face::Wide) => &classic::IDIRECTINPUTDEVICEW,
        (Kind::Device(Edition::Classic, _, _), Face::Unknown) => &classic::IDIRECTINPUTDEVICE_UNKNOWN,
    }
}

/// `kind` の新しいオブジェクトを `face` のポインタで作り、出力先へ書いて DI_OK を返す。最後のエラーは、IDirectInput と dinput8.dll の
/// 装置では Windows が DLL の道筋を尋ねた跡の ERROR_INSUFFICIENT_BUFFER、dinput.dll の装置では 0 になる。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)。出力先に書けなければ access violation
/// - 後: 参照 1 の新しいオブジェクトのポインタを `out` に書いて DI_OK、最後のエラーは ERROR_INSUFFICIENT_BUFFER (dinput.dll の装置は 0) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, Va, Face, Kind) -> Result<Reply, End>)]
pub(crate) fn made(ctx: &mut Ctx<'_, '_, Dinput8>, out: Va, face: Face, kind: Kind) -> Result<Reply, End> {
    let addr = ctx.com_object(interface(kind, face))?;
    ctx.dll_mut().objects.insert(face, addr, kind);
    if let Err(reply) = ctx.write_or_raise(out, &addr.to_le_bytes())? {
        return Ok(reply);
    }
    let error = match kind {
        Kind::Input(_) | Kind::Device(Edition::Eight, _, _) => WinError::INSUFFICIENT_BUFFER,
        Kind::Device(Edition::Classic, _, _) => WinError::SUCCESS,
    };
    ctx.fail(error, DI_OK)
}

/// 出力先に NULL を書いて失敗の値 `result` を返す。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: `out` に NULL を書いて `result`。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, Va, u32) -> Result<Reply, End>)]
pub(crate) fn refused(ctx: &mut Ctx<'_, '_, Dinput8>, out: Va, result: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(out, &[0; 4])? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// 新しいオブジェクトを求める GUID (集約しない)。
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, Va, u32) -> Result<Result<[u8; 16], Reply>, End>)]
fn requested(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, at: Va, outer: u32) -> Result<Result<[u8; 16], Reply>, End> {
    if outer != 0 {
        return Err(unsupported(api, Dinput8Case::Aggregated));
    }
    ctx.read_or_raise(at)
}

/// 作る関数の出力先を確かめ、求める IID を読む。
///
/// # 契約
/// - 拒む: 集約なら `End`。IID を読めなければ access violation
/// - 後: 出力先が NULL なら E_POINTER の答え (最後のエラーは変えない)、他は `iid` の GUID @test(sake::guests dinput7::the_default_host_matches_windows) @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, (Va, Va, u32)) -> Result<Result<[u8; 16], Reply>, End>)]
pub(crate) fn requested_input(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, (iid, out, outer): (Va, Va, u32)) -> Result<Result<[u8; 16], Reply>, End> {
    if out.get() == 0 {
        return Ok(Err(Reply::Return(E_POINTER)));
    }
    requested(ctx, api, iid, outer)
}

/// モジュールと版を確かめて、世代 `edition` の IDirectInput を `face` のポインタで作る。
///
/// # 契約
/// - 拒む: 読み込んだイメージの基底でないモジュールなら `End`。出力先に書けなければ access violation
/// - 後: NULL のモジュールは (版に依らず) E_INVALIDARG で最後のエラーは 0。作れない版は [`version_failure`] の値で最後のエラーは ERROR_INSUFFICIENT_BUFFER。他は `face` のポインタを書いて DI_OK。失敗は出力先に NULL を書く @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, (u32, u32, Va), (Edition, Face)) -> Result<Reply, End>)]
pub(crate) fn new_input(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, (instance, version, out): (u32, u32, Va), (edition, face): (Edition, Face)) -> Result<Reply, End> {
    if instance == 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
        return refused(ctx, out, DIERR_INVALIDPARAM);
    }
    if ctx.core().guest_image_at(instance).map(|(base, _, _)| base) != Some(instance) {
        return Err(unsupported(api, Dinput8Case::OtherInstance));
    }
    if let Some(failure) = version_failure(edition, version) {
        ctx.set_last_error(WinError::INSUFFICIENT_BUFFER)?;
        return refused(ctx, out, failure);
    }
    made(ctx, out, face, Kind::Input(edition))
}

/// DirectInput8Create — IDirectInput8 を作る。
///
/// # 契約
/// - 拒む: 集約、読み込んだイメージの基底でないモジュールなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: 出力先が NULL なら E_POINTER。IDirectInput8A・W・IUnknown の他の IID は E_NOINTERFACE (どちらも最後のエラーは変えない)。NULL のモジュールは (版に依らず) E_INVALIDARG で最後のエラーは 0。0x0800 でない版は [`version_failure`] の値で最後のエラーは ERROR_INSUFFICIENT_BUFFER。他は IID のポインタを書いて DI_OK。失敗は出力先に NULL を書く @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (Hinstance, Revision, Va, Va, ComObject)) -> Result<Reply, End>)]
fn direct_input8_create(ctx: &mut Ctx<'_, '_, Dinput8>, (instance, version, iid, out, outer): (Hinstance, Revision, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "DirectInput8Create";
    let wanted = match requested_input(ctx, API, (iid, out, outer.0))? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let Some(face) = wanted_face(Kind::Input(Edition::Eight), wanted) else { return refused(ctx, out, E_NOINTERFACE) };
    new_input(ctx, API, (instance.0, version.0, out), (Edition::Eight, face))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: DirectInput のオブジェクトでないポインタ、NULL の IID か出力先なら `End`。読めないか書けなければ access violation
/// - 後: 自分のインターフェイスの A・W・IUnknown なら、面ごとに決まった一つのポインタを書き、参照を一つ増やして S_OK。他は NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面の区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn query_interface(ctx: &mut Ctx<'_, '_, Dinput8>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::QueryInterface";
    let kind = ctx.dll().objects.kind(this.0).ok_or(unsupported(API, Dinput8Case::NotObject))?;
    if iid.get() == 0 || out.get() == 0 {
        return Err(unsupported(API, Dinput8Case::NullInterfaceOut));
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let Some(face) = wanted_face(kind, wanted) else { return refused(ctx, out, E_NOINTERFACE) };
    let addr = if let Some(addr) = ctx.dll().objects.face(this.0, face) {
        addr
    } else {
        let addr = ctx.com_object(interface(kind, face))?;
        ctx.dll_mut().objects.add_face(this, face, addr)?;
        addr
    };
    ctx.dll_mut().objects.add_ref(this.0, unsupported(API, Dinput8Case::NotObject))?;
    Ok(match ctx.write_or_raise(out, &addr.to_le_bytes())? {
        Ok(()) => Reply::Return(DI_OK),
        Err(reply) => reply,
    })
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: DirectInput のオブジェクトでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn add_ref(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (ComObject,)) -> Result<Reply, End> {
    let refs = ctx.dll_mut().objects.add_ref(this.0, unsupported("IDirectInput8::AddRef", Dinput8Case::NotObject))?;
    Ok(Reply::Return(refs))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: DirectInput のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 なら全ての面のポインタを空ける (IDirectInput8 を放しても、作った装置は残る) @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn release(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (ComObject,)) -> Result<Reply, End> {
    let body = ctx.dll().objects.identity(this.0);
    let (dropped, kind) = ctx.dll_mut().objects.release_kind(this.0).ok_or(unsupported("IDirectInput8::Release", Dinput8Case::NotObject))?;
    match dropped {
        Dropped::Left(left) => Ok(Reply::Return(left)),
        Dropped::Last(faces) => {
            if let Some(Kind::Device(_, _, device)) = kind {
                needs::close(ctx, device.feed());
                if let Some(body) = body {
                    ctx.dll_mut().app.forget(body);
                }
                if let Some(event) = device.event() {
                    let process = ctx.core().process;
                    ctx.env().kernel.release_object(process, event)?;
                }
            }
            for face in faces {
                ctx.free_com_object(face)?;
            }
            Ok(Reply::Return(0))
        }
    }
}

/// 呼ばれた IDirectInput のポインタ `this` と同じ A か W の面。
///
/// # 契約
/// - 後: `this` が W のポインタなら W、他は A @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
pub(super) fn same_face(ctx: &Ctx<'_, '_, Dinput8>, this: u32) -> Face {
    if ctx.dll().objects.face(this, Face::Wide) == Some(this) { Face::Wide } else { Face::Ansi }
}

/// IDirectInput8::CreateDevice — 装置を作る。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタ、集約、システムのキーボードとマウスの他の dinput.h の決まった装置なら `End`。GUID を読めないか出力先に書けなければ access violation
/// - 後: GUID か出力先が NULL なら E_POINTER で最後のエラーは変えない。GUID_SysKeyboard と GUID_SysMouse は呼ばれた面と同じ A か W の新しい装置を書いて DI_OK。他の GUID は NULL を書いて DIERR_DEVICENOTREG で最後のエラーは 0 @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(crate) fn create_device(ctx: &mut Ctx<'_, '_, Dinput8>, (this, device, out, outer): (ComObject, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::CreateDevice";
    let Some(Kind::Input(edition)) = ctx.dll().objects.kind(this.0) else {
        return Err(unsupported(API, Dinput8Case::NotInput));
    };
    if device.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let wanted = match requested(ctx, API, device, outer.0)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let face = same_face(ctx, this.0);
    new_device(ctx, API, wanted, (edition, face, out))
}

/// 装置の GUID `wanted` の新しい装置を、世代 `edition` の `face` のポインタで作る。
///
/// # 契約
/// - 拒む: システムのキーボードとマウスの他の dinput.h の決まった装置なら `End`。出力先に書けなければ access violation
/// - 後: GUID_SysKeyboard と GUID_SysMouse は新しい装置を書いて DI_OK。他の GUID は NULL を書いて DIERR_DEVICENOTREG で最後のエラーは 0 @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput7::the_default_host_matches_windows) @test(sake::guests dinputformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, [u8; 16], (Edition, Face, Va)) -> Result<Reply, End>)]
fn new_device(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, wanted: [u8; 16], (edition, face, out): (Edition, Face, Va)) -> Result<Reply, End> {
    match device_of(wanted) {
        DeviceGuid::Keyboard(instance) => made(ctx, out, face, Kind::Device(edition, Gear::Keyboard, Device::new(instance))),
        DeviceGuid::Mouse(instance) => {
            let travel = needs::travel(ctx, edition, 0);
            made(ctx, out, face, Kind::Device(edition, Gear::Mouse(travel), Device::new(instance)))
        }
        DeviceGuid::OtherSystem => Err(unsupported(api, Dinput8Case::OtherDevice)),
        DeviceGuid::Unknown => {
            ctx.set_last_error(WinError::SUCCESS)?;
            refused(ctx, out, DIERR_DEVICENOTREG)
        }
    }
}

/// IDirectInput7::CreateDeviceEx — 装置を、求める IID のポインタで作る。
///
/// # 契約
/// - 拒む: IDirectInput でないポインタ、集約、NULL の IID、[`new_device`] の拒むものなら `End`。GUID か IID を読めないか出力先に書けなければ access violation
/// - 後: 出力先が NULL なら E_POINTER。装置の持たない IID は NULL を書いて E_NOINTERFACE (装置の GUID より先に確かめる)。装置の GUID が NULL なら NULL を書いて E_POINTER。どれも最後のエラーは変えない。他は IID の面のポインタで [`new_device`] の答え @test(sake::guests dinput7::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(crate) fn create_device_ex(ctx: &mut Ctx<'_, '_, Dinput8>, (this, device, iid, out, outer): (ComObject, Va, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirectInput7::CreateDeviceEx";
    let Some(Kind::Input(edition)) = ctx.dll().objects.kind(this.0) else {
        return Err(unsupported(API, Dinput8Case::NotInput));
    };
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if iid.get() == 0 {
        return Err(unsupported(API, Dinput8Case::NullInterfaceOut));
    }
    let face = match requested(ctx, API, iid, outer.0)? {
        Ok(iid) => wanted_face(Kind::Device(edition, Gear::Keyboard, Device::NEW), iid),
        Err(reply) => return Ok(reply),
    };
    let Some(face) = face else { return refused(ctx, out, E_NOINTERFACE) };
    if device.get() == 0 {
        return refused(ctx, out, E_POINTER);
    }
    match requested(ctx, API, device, outer.0)? {
        Ok(wanted) => new_device(ctx, API, wanted, (edition, face, out)),
        Err(reply) => Ok(reply),
    }
}

/// 装置の状態を書き換えられる形で借りる。
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32) -> Result<&mut Device, End>)]
pub(super) fn device<'a>(ctx: &'a mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<&'a mut Device, End> {
    ctx.dll_mut().device(this).ok_or(unsupported(api, Dinput8Case::NotDevice))
}

/// 装置の種類。
pub(super) fn gear(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Gear, End> {
    ctx.dll().objects.kind(this).and_then(Kind::gear).ok_or(unsupported(api, Dinput8Case::NotDevice))
}

/// 装置を作った DLL の世代。
pub(super) fn edition(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Edition, End> {
    ctx.dll().objects.kind(this).map(Kind::edition).ok_or(unsupported(api, Dinput8Case::NotDevice))
}

/// `edition` の装置を取得する前の、最後のエラーに効く様子。
///
/// # 契約
/// - 後: dinput.dll は、どれかの dinput.dll の装置を取得していて失っていないか。dinput8.dll は、dinput8.dll の装置をまだ取得したことが無いか @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn before(ctx: &Ctx<'_, '_, Dinput8>, edition: Edition) -> Before {
    match edition {
        Edition::Eight => Before::Eight { first: !ctx.dll().acquired },
        Edition::Classic => Before::Classic {
            others: ctx.dll().objects.kinds().into_iter().any(|kind| {
                matches!(kind, Kind::Device(Edition::Classic, _, device)
                    if matches!(device.standing(needs::front(ctx, device.window())), Standing::Acquired { .. }))
            }),
        },
    }
}

/// 装置の協調レベルに結び付いた前面の様子。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 前面のウィンドウと、装置の協調レベルのウィンドウが活性でなくなった回数 @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32) -> Result<Front, End>)]
pub(super) fn front(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Front, End> {
    let window = device(ctx, api, this)?.window();
    Ok(needs::front(ctx, window))
}

/// IDirectInputDevice8::SetDataFormat — 状態の形を据える。
///
/// # 契約
/// - 拒む: 装置でないポインタと、[`custom()`] の測っていない形式なら `End`。形式を読めなければ access violation
/// - 後: NULL は E_POINTER、形の誤りは DIERR_INVALIDPARAM ([`header`])、取得していれば DIERR_ACQUIRED、決まった形式は据えて DI_OK、他は [`custom()`] の答え。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 形式を読むために借りる。装置は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn set_data_format(ctx: &mut Ctx<'_, '_, Dinput8>, (this, format): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SetDataFormat";
    device(ctx, API, this.0)?;
    if format.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    // 大きさを先に確かめる: 古い大きさの構造体の後ろは読まない。
    match ctx.read_or_raise::<u32>(format)? {
        Ok(FORMAT_SIZE) => {}
        Ok(_) => return Ok(Reply::Return(DIERR_INVALIDPARAM)),
        Err(reply) => return Ok(reply),
    }
    let words = match ctx.read_or_raise::<[u32; 6]>(format)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if header(words) == Header::Invalid {
        return Ok(Reply::Return(DIERR_INVALIDPARAM));
    }
    let gear = gear(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    if acquired(ctx, API, this.0, front)? {
        return Ok(Reply::Return(DIERR_ACQUIRED));
    }
    let layout = match standard(ctx, words, gear)? {
        Ok(Some(layout)) => layout,
        Ok(None) => match custom(ctx, this.0, words, gear)? {
            Ok(layout) => layout,
            Err(reply) => return Ok(reply),
        },
        Err(reply) => return Ok(reply),
    };
    let result = device(ctx, API, this.0)?.set_format(front, layout);
    if result == DI_OK {
        forget_app_data(ctx, API, this.0)?;
    }
    Ok(Reply::Return(result))
}

/// 装置を作った DLL。
pub(super) fn core_api(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Abi, End> {
    Ok(match edition(ctx, api, this)? {
        Edition::Classic => Abi::Classic,
        Edition::Eight => Abi::Eight,
    })
}

/// 装置の番号。
fn identity(ctx: &Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<BodyId, End> {
    ctx.dll().objects.identity(this).ok_or(unsupported(api, Dinput8Case::NotDevice))
}

/// 装置の応用の値を忘れる。
fn forget_app_data(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<(), End> {
    let body = identity(ctx, api, this)?;
    ctx.dll_mut().app.forget(body);
    Ok(())
}

/// 装置の形式と、その形式の中の位置で据えた応用の値を忘れる。
fn forget_format(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<(), End> {
    device(ctx, api, this)?.forget_format();
    forget_app_data(ctx, api, this)
}

/// 頭 `words` の形式が、装置 `gear` の決まった形式 (`c_dfDIKeyboard`・`c_dfDIMouse`) そのものなら、その形。
///
/// # 契約
/// - 拒む: オブジェクトを読めなければ access violation
/// - 後: 頭と全てのオブジェクトが決まった形式と同じなら `Some` @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 形式を読むために借りる。装置は変えない
///
/// 篩型で絞らない: 語はどの値でも (ゲストの構造体を写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, [u32; 6], Gear) -> Result<Result<Option<Layout>, Reply>, End>)]
fn standard(ctx: &mut Ctx<'_, '_, Dinput8>, words: [u32; 6], gear: Gear) -> Result<Result<Option<Layout>, Reply>, End> {
    let (objects, count, layout) = match (header(words), gear) {
        (Header::Keyboard(objects), Gear::Keyboard) => (objects, keyboard::STATE_LEN, Layout::Keyboard),
        (Header::Unmeasured, Gear::Mouse(_)) if mouse::is_mouse(words) => {
            let [_, _, _, _, count, objects] = words;
            (objects, count, Layout::Mouse)
        }
        (Header::Keyboard(_) | Header::Invalid | Header::Unmeasured, _) => return Ok(Ok(None)),
    };
    for index in 0..count {
        let part = match object_part(ctx, objects.wrapping_add(index.wrapping_mul(OBJECT_SIZE)))? {
            Ok(part) => part,
            Err(reply) => return Ok(Err(reply)),
        };
        let words = [part.offset, part.kind, part.flags];
        let known = match gear {
            Gear::Keyboard => part.guid == Some(KEY) && u8::try_from(index).is_ok_and(|index| is_key(index, words)),
            Gear::Mouse(_) => mouse::is_part(index, part.guid, words),
        };
        if !known {
            return Ok(Ok(None));
        }
    }
    Ok(Ok(Some(layout)))
}

/// 自作の形式の形 ([`Assignment`])。割り当てられなければ装置の前の形式も忘れて、その答え。
///
/// # 契約
/// - 拒む: DIOBJECTDATAFORMAT の大きさが 16 でないか、状態の大きさが 0x10000 より大きく 0x7FFFFFFC より小さいもの (測っていない) なら `End`。オブジェクトを読めなければ access violation
/// - 後: 頭の受けない旗は DIERR_INVALIDPARAM、数があって表が NULL なら E_POINTER で、どちらも装置は変えない。状態が大きすぎれば ERROR_ARITHMETIC_OVERFLOW の HRESULT、割り当てられなければ DIERR_INVALIDPARAM で、どちらも前の形式を忘れる @test(sake::guests dinputformat::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 形式を読むために借りる
///
/// 篩型で絞らない: 語はどの値でも (ゲストの構造体を写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32, [u32; 6], Gear) -> Result<Result<Layout, Reply>, End>)]
fn custom(ctx: &mut Ctx<'_, '_, Dinput8>, this: u32, words: [u32; 6], gear: Gear) -> Result<Result<Layout, Reply>, End> {
    const API: &str = "IDirectInputDevice8::SetDataFormat";
    let [_, object_size, flags, data_size, count, objects] = words;
    if object_size != OBJECT_SIZE || (MEASURED_STATE < data_size && data_size < OVERFLOWING_STATE) {
        return Err(unsupported(API, Dinput8Case::OtherDataFormat));
    }
    if data_size >= OVERFLOWING_STATE {
        forget_format(ctx, API, this)?;
        return Ok(Err(Reply::Return(ARITHMETIC_OVERFLOW)));
    }
    if objects == 0 && count != 0 {
        return Ok(Err(Reply::Return(E_POINTER)));
    }
    let kind = match gear {
        Gear::Keyboard => custom::Kind::Keyboard,
        Gear::Mouse(_) => custom::Kind::Mouse,
    };
    let Some(mut assignment) = Assignment::new(kind, flags, data_size) else { return Ok(Err(Reply::Return(DIERR_INVALIDPARAM))) };
    for index in 0..count {
        let part = match object_part(ctx, objects.wrapping_add(index.wrapping_mul(OBJECT_SIZE)))? {
            Ok(part) => part,
            Err(reply) => return Ok(Err(reply)),
        };
        let Some(next) = assignment.take(part) else {
            forget_format(ctx, API, this)?;
            return Ok(Err(Reply::Return(DIERR_INVALIDPARAM)));
        };
        assignment = next;
    }
    let custom = assignment.finish();
    let number = u32::try_from(ctx.dll_mut().intern(custom)).map_err(|_| state("DirectInput のデータの形式の数が 32 ビットを超えた"))?;
    Ok(Ok(Layout::Custom { number, size: custom.size() }))
}

/// `at` の DIOBJECTDATAFORMAT。
///
/// # 契約
/// - 拒む: 読めなければ access violation
/// - 後: 構造体の中身 (GUID は NULL なら `None`) @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32) -> Result<Result<Part, Reply>, End>)]
fn object_part(ctx: &mut Ctx<'_, '_, Dinput8>, at: u32) -> Result<Result<Part, Reply>, End> {
    let [guid_at, offset, kind, flags] = match ctx.read_or_raise::<[u32; 4]>(Va::new(at))? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    let part = Part { guid: None, offset, kind, flags };
    if guid_at == 0 {
        return Ok(Ok(part));
    }
    Ok(ctx.read_or_raise::<[u8; 16]>(Va::new(guid_at))?.map(|guid| Part { guid: Some(guid), ..part }))
}

/// 装置を取得しているか (取得している間は形式も協調レベルも変えられない)。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::standing`] が取得中なら真 @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32, Front) -> Result<bool, End>)]
fn acquired(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32, front: Front) -> Result<bool, End> {
    Ok(matches!(device(ctx, api, this)?.standing(front), Standing::Acquired { .. }))
}

/// IDirectInputDevice8::SetCooperativeLevel — 取得の仕方とウィンドウを据える。
///
/// # 契約
/// - 拒む: 装置でないポインタ、[`level`] の測っていない旗、無いウィンドウなら `End`
/// - 後: 取得していれば (旗とウィンドウに依らず) DIERR_ACQUIRED、[`level`] の失敗の値、子ウィンドウなら E_HANDLE、他は据えて DI_OK。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Hwnd, Flags)) -> Result<Reply, End>)]
pub(crate) fn set_cooperative_level(ctx: &mut Ctx<'_, '_, Dinput8>, (this, hwnd, flags): (ComObject, Hwnd, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SetCooperativeLevel";
    let front = front(ctx, API, this.0)?;
    // 取得している間は、旗とウィンドウを確かめる前に断る (guest/dinput8.golden の background.coop.bad・no_window)。
    if acquired(ctx, API, this.0, front)? {
        return Ok(Reply::Return(DIERR_ACQUIRED));
    }
    let level = match level(hwnd, flags.0) {
        LevelAnswer::Set(level) => level,
        LevelAnswer::Fail(result) => return Ok(Reply::Return(result)),
        LevelAnswer::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherCooperativeFlags)),
    };
    if hwnd.0 != 0 && !needs::attachable(ctx, API, hwnd)? {
        return Ok(Reply::Return(E_HANDLE));
    }
    Ok(Reply::Return(device(ctx, API, this.0)?.set_level(front, level)))
}

/// 前面を失った取得の、失うまでのマウスの動きを合計に足す。取得し直すか放す前に一度だけ呼ぶ。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 失った取得のマウスは、ウィンドウが活性でなくなったときまで読んだことになる。他は何も変えない @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32, Front) -> Result<(), End>)]
fn settle_lost(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32, front: Front) -> Result<(), End> {
    let held = device(ctx, api, this)?;
    if held.standing(front) != Standing::Lost {
        return Ok(());
    }
    let (window, feed) = (held.window(), held.feed());
    let edition = edition(ctx, api, this)?;
    if let Some(travel) = needs::left(ctx, edition, window, feed) {
        ctx.dll_mut().read_to(this, travel);
    }
    Ok(())
}

/// IDirectInputDevice8::Acquire — 装置を取得する。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::acquire`] の答えと、成功すれば [`error_after_acquire`] の最後のエラー。取得したマウスの動きは、取得してからのものだけになる @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取得した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn acquire(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::Acquire";
    let events = needs::events(ctx, gear(ctx, API, this.0)?);
    let edition = edition(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    let before = before(ctx, edition);
    settle_lost(ctx, API, this.0, front)?;
    let answer = device(ctx, API, this.0)?.acquire(front, events);
    if answer.result == DI_OK {
        if matches!(before, Before::Eight { .. }) {
            ctx.dll_mut().acquired = true;
        }
        listen(ctx, API, this.0)?;
        let feed = device(ctx, API, this.0)?.feed();
        let travel = needs::travel(ctx, edition, feed);
        ctx.dll_mut().mark_at(this.0, travel);
        if let Some(error) = error_after_acquire(before, answer.foreground) {
            ctx.set_last_error(error)?;
        }
    }
    Ok(Reply::Return(answer.result))
}

/// IDirectInputDevice8::Unacquire — 装置を放す。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::unacquire`] の答えと、[`error_after_unacquire`] の最後のエラー @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 放した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn unacquire(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::Unacquire";
    let front = front(ctx, API, this.0)?;
    let edition = edition(ctx, API, this.0)?;
    settle_lost(ctx, API, this.0, front)?;
    let feed = device(ctx, API, this.0)?.feed();
    let travel = needs::travel(ctx, edition, feed);
    let result = device(ctx, API, this.0)?.unacquire(front);
    if result == DI_OK {
        ctx.dll_mut().read_to(this.0, travel);
        if let Some(watch) = needs::feed(ctx, feed) {
            watch.stop();
        }
    }
    if let Some(error) = error_after_unacquire(edition, result) {
        ctx.set_last_error(error)?;
    }
    Ok(Reply::Return(result))
}

/// IDirectInputDevice8::GetDeviceState — 今の状態を読む。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。書けない番地なら access violation
/// - 後: [`Device::readable`] の失敗の値なら何も書かない。読めれば、取得してから届いたキーの出来事だけの状態か、前に読んでからのマウスの動きと押しているボタンを書いて DI_OK。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, DataLength, Va)) -> Result<Reply, End>)]
pub(crate) fn get_device_state(ctx: &mut Ctx<'_, '_, Dinput8>, (this, size, data): (ComObject, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetDeviceState";
    let gear = gear(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    let (layout, since) = match device(ctx, API, this.0)?.readable(front, size.0) {
        Ok(read) => read,
        Err(result) => return Ok(Reply::Return(result)),
    };
    let written = match (gear, layout) {
        (_, Layout::Custom { number, .. }) => {
            let custom = ctx.dll().formats.get(host_len(number)).copied().ok_or(state("DirectInput のデータの形式の表に番号が無い"))?;
            let state = custom_state(ctx, this.0, gear, &custom, since)?;
            ctx.write_or_raise(data, state.as_slice())?
        }
        (Gear::Keyboard, _) => {
            let state = needs::keys_since(ctx, since);
            ctx.write_or_raise(data, &state)?
        }
        (Gear::Mouse(_), Layout::Keyboard | Layout::Nothing) => return Err(unsupported(API, Dinput8Case::OtherDataFormat)),
        (Gear::Mouse(_), Layout::Mouse) => {
            let axes = axes(ctx, API, this.0)?;
            let state = mouse::state(moves(axes), needs::buttons(ctx));
            ctx.write_or_raise(data, &state)?
        }
        (Gear::Mouse(_), Layout::Axis(axis, place)) => {
            let axes = axes(ctx, API, this.0)?;
            let moved = axis.of(moves(axes));
            match place {
                Place::Whole => ctx.write_or_raise(data, &moved.to_le_bytes())?,
                Place::Late => ctx.write_or_raise(data, &mouse::late(moved))?,
            }
        }
    };
    Ok(match written {
        Ok(()) => Reply::Return(DI_OK),
        Err(reply) => reply,
    })
}

/// IDirectInputDevice8::Poll — キーボードとマウスは読むものが無いので、取得の状態だけを答える。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::poll`] の答え @test(sake::guests dinputcaps::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn poll(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::Poll";
    let edition = edition(ctx, API, this.0)?;
    let front = front(ctx, API, this.0)?;
    Ok(Reply::Return(device(ctx, API, this.0)?.poll(front, edition)))
}

/// 装置の種類 (データの形式の側の呼び名)。
pub(super) const fn gear_kind(gear: Gear) -> custom::Kind {
    match gear {
        Gear::Keyboard => custom::Kind::Keyboard,
        Gear::Mouse(_) => custom::Kind::Mouse,
    }
}

/// 呼び出し側の構造体 `at` の dwSize。
///
/// # 契約
/// - 拒む: 読めない番地なら access violation
/// - 後: NULL は E_POINTER の答え、他は `at` の語 @test(sake::guests dinputcaps::the_default_host_matches_windows) @test(sake::guests dinputobjects::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, Va) -> Result<Result<u32, Reply>, End>)]
pub(super) fn asked_size(ctx: &mut Ctx<'_, '_, Dinput8>, at: Va) -> Result<Result<u32, Reply>, End> {
    if at.get() == 0 {
        return Ok(Err(Reply::Return(E_POINTER)));
    }
    ctx.read_or_raise(at)
}

/// IDirectInputDevice8::GetCapabilities — DIDEVCAPS を書く。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。読み書きできない番地なら access violation
/// - 後: NULL は E_POINTER、知らない dwSize は E_INVALIDARG で何も書かず、他は [`caps::words`] を dwSize の後に書いて DI_OK @test(sake::guests dinputcaps::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_capabilities(ctx: &mut Ctx<'_, '_, Dinput8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::GetCapabilities";
    let classic = edition(ctx, API, this.0)? == Edition::Classic;
    let kind = gear_kind(gear(ctx, API, this.0)?);
    let size = match asked_size(ctx, out)? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    let Some(words) = caps::words(kind, classic, size) else {
        return Ok(Reply::Return(DIERR_INVALIDPARAM));
    };
    let mut at = out;
    for word in words.iter().take(caps::count(size)) {
        at = at.wrapping_add(4);
        if let Err(reply) = ctx.write_or_raise(at, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(DI_OK))
}

/// 取得しているマウス `this` を今まで読む。前に読んでからの動きと、取得していた間の合計。
///
/// # 契約
/// - 拒む: マウスでないポインタなら `End`
/// - 後: [`Dinput8::read_to`] の答え @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinputformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32) -> Result<(Travel, Travel), End>)]
fn read_mouse(ctx: &mut Ctx<'_, '_, Dinput8>, this: u32) -> Result<(Travel, Travel), End> {
    let edition = edition(ctx, "IDirectInputDevice8::GetDeviceState", this)?;
    let feed = device(ctx, "IDirectInputDevice8::GetDeviceState", this)?.feed();
    let travel = needs::travel(ctx, edition, feed);
    ctx.dll_mut().read_to(this, travel).ok_or(unsupported("IDirectInputDevice8::GetDeviceState", Dinput8Case::NotDevice))
}

/// 決まった形式のマウスの軸の量: DIPROP_AXISMODE が絶対なら取得していた間の合計、他は前に読んでからの動き。
fn axes(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<Travel, End> {
    let absolute = device(ctx, api, this)?.absolute() == Some(true);
    let (moved, total) = read_mouse(ctx, this)?;
    Ok(if absolute { total } else { moved })
}

/// 取得した装置の出来事の行き先を開く。前の取得のバッファは、大きさが同じなら引き継ぐ。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 取得した装置の行き先ができる @test(sake::guests dinputdata::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn listen(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<(), End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

/// 装置の据えた形式。据えていなければ `None`。
pub(super) fn shape(ctx: &Ctx<'_, '_, Dinput8>, held: Device) -> Result<Option<Shape>, End> {
    let Some(layout) = held.format() else { return Ok(None) };
    let custom = match layout {
        Layout::Custom { number, .. } => Some(ctx.dll().formats.get(host_len(number)).copied().ok_or(state("DirectInput のデータの形式の表に番号が無い"))?),
        Layout::Keyboard | Layout::Mouse | Layout::Axis(..) | Layout::Nothing => None,
    };
    Ok(Some(Shape::new(layout, custom)))
}

/// プロパティの引数を読んだもの。
struct Asked {
    held: Device,
    id: u32,
    gear: custom::Kind,
    header: PropertyHeader,
}

/// プロパティの引数を読む。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。読めない番地なら access violation
/// - 後: 装置・プロパティの番号・DIPROPHEADER の四つの語 @test(sake::guests dinputproperty::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの構造体はどの値でも (読むだけ)
fn asked(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32, property: Va, header: Va) -> Result<Result<Asked, Reply>, End> {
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
const NAME_FIELD: usize = 260;

/// IDirectInputDevice8::GetProperty。
///
/// # 契約
/// - 拒む: [`asked`] の拒むものと、Windows で測っていない引数は `End`
/// - 後: 引数の誤りは [`property::get`] の値。他は dwData か範囲か名前を書いて返す値 @test(sake::guests dinputproperty::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
const FFGAIN_MAX: u32 = 10_000;

/// IDirectInputDevice8::SetEventNotification — 状態が変わったときと取得を失ったときに立てるイベントを据える。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 取得していれば DIERR_ACQUIRED、NULL は外して DI_OK、イベントでないハンドルは E_HANDLE、他は [`Device::set_event`] の答え @test(sake::guests dinputnotify::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

/// 自作の形式 `custom` の今の状態。
///
/// # 契約
/// - 拒む: マウスの装置でマウスでないポインタなら `End`
/// - 後: キーボードは取得してからのキーの状態、マウスは相対なら前に読んでからの動き、絶対なら取得していた間の動きの合計と
///   押しているボタンを [`custom::Custom::write`] で並べたもの @test(sake::guests dinputformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 形式はどれでも (並べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, u32, Gear, &custom::Custom, u64) -> Result<Vec<u8>, End>)]
fn custom_state(ctx: &mut Ctx<'_, '_, Dinput8>, this: u32, gear: Gear, custom: &custom::Custom, since: u64) -> Result<Vec<u8>, End> {
    let mut state = vec![0; host_len(custom.size())];
    match gear {
        Gear::Keyboard => {
            let keys = needs::keys_since(ctx, since);
            custom.write(&mut state, |number| Value::Button(keys.get(number).copied().absent_default(Absent::PastEnd)));
        }
        Gear::Mouse(_) => {
            let absolute = device(ctx, "IDirectInputDevice8::GetDeviceState", this)?.absolute().absent(Absent::Unset, custom.is_absolute());
            let (moved, total) = read_mouse(ctx, this)?;
            let [x, y, wheel] = moves(if absolute { total } else { moved });
            let [left, right, middle] = needs::buttons(ctx);
            let objects = [Value::Axis(x), Value::Axis(y), Value::Axis(wheel), Value::Button(left), Value::Button(right), Value::Button(middle)];
            custom.write(&mut state, |number| objects.get(number).copied().absent(Absent::PastEnd, Value::Button(0)));
        }
    }
    Ok(state)
}

/// 右・下・前の回転の順の動き。
///
/// # 契約
/// - 後: 合計の三つの軸 @test(sake::guests dinput5::the_default_host_matches_windows)
///
/// 篩型で絞らない: 動きはどの値でも (並べるだけ)
const fn moves(travel: Travel) -> [i32; 3] {
    [travel.x, travel.y, travel.wheel]
}
