//! dinput8 の関数の表 (`DirectInput8Create`) と、IDirectInput8・IDirectInputDevice8 の方法。
//!
//! 装置の取得の規則は [`super::device`]、参照の数とポインタは [`super::object`] にあり、ここはゲストのメモリと最後のエラーを扱う。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Dinput8Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::{IID_IUNKNOWN, Interface, guid};
use crate::win::user32::Hwnd;

use super::Dinput8;
use super::create::{Enumeration, enumeration, version_failure};
use super::device::{DI_OK, DIERR_INVALIDPARAM, Device, LevelAnswer, level};
use super::keyboard::{FORMAT_SIZE, Header, OBJECT_SIZE, STATE_LEN, header, is_key};
use super::object::{Dropped, Face, Kind};
use super::{needs, vtables};

/// 実装している dinput8 の関数。
pub static APIS: [Api; 1] = [
    api!(Dinput8, "DirectInput8Create", direct_input8_create),
];

/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// DIERR_DEVICENOTREG。
const DIERR_DEVICENOTREG: u32 = 0x8004_0154;

/// IID_IDirectInput8A。
const IID_INPUT_A: [u8; 16] = guid(0xBF79_8030, 0x483A, 0x4DA2, [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00]);
/// IID_IDirectInput8W。
const IID_INPUT_W: [u8; 16] = guid(0xBF79_8031, 0x483A, 0x4DA2, [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00]);
/// IID_IDirectInputDevice8A。
const IID_DEVICE_A: [u8; 16] = guid(0x54D4_1080, 0xDC15, 0x4833, [0xA4, 0x1B, 0x74, 0x8F, 0x73, 0xA3, 0x81, 0x79]);
/// IID_IDirectInputDevice8W。
const IID_DEVICE_W: [u8; 16] = guid(0x54D4_1081, 0xDC15, 0x4833, [0xA4, 0x1B, 0x74, 0x8F, 0x73, 0xA3, 0x81, 0x79]);
/// GUID_SysKeyboard。
const KEYBOARD: [u8; 16] = system_device(0x6F1D_2B61);
/// GUID_Key。
const KEY: [u8; 16] = guid(0x5572_8220, 0xD33C, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00]);
/// システムのキーボードの他の、dinput.h の決まった装置の GUID の最初の語 (GUID_SysMouse・GUID_Joystick・GUID_SysMouseEm・
/// GUID_SysMouseEm2・GUID_SysKeyboardEm・GUID_SysKeyboardEm2)。
const OTHER_DEVICES: [u32; 6] = [0x6F1D_2B60, 0x6F1D_2B70, 0x6F1D_2B80, 0x6F1D_2B81, 0x6F1D_2B82, 0x6F1D_2B83];

/// 最初の語が `data1` の、dinput.h の決まった装置の GUID。
///
/// # 契約
/// - 後: `data1` の他は決まった装置に共通の GUID
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(u32) -> [u8; 16])]
const fn system_device(data1: u32) -> [u8; 16] {
    guid(data1, 0xD5A0, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00])
}

/// `kind` のオブジェクトへの照会 `iid` が求める面。
///
/// # 契約
/// - 拒む: そのオブジェクトの持たないインターフェイスなら `None`
/// - 後: IUnknown、A、W の面 @test(sake::guests dinput8::the_default_host_matches_windows)
///
/// 篩型で絞らない: GUID はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Kind, [u8; 16]) -> Option<Face>)]
fn wanted_face(kind: Kind, iid: [u8; 16]) -> Option<Face> {
    let (ansi, wide) = match kind {
        Kind::Input => (IID_INPUT_A, IID_INPUT_W),
        Kind::Keyboard(_) => (IID_DEVICE_A, IID_DEVICE_W),
    };
    if iid == ansi {
        Some(Face::Ansi)
    } else if iid == wide {
        Some(Face::Wide)
    } else if iid == IID_IUNKNOWN {
        Some(Face::Unknown)
    } else {
        None
    }
}

/// `kind` のオブジェクトの `face` の仮想関数の表。
///
/// # 契約
/// - 後: 種類と面ごとの表
const fn interface(kind: Kind, face: Face) -> &'static Interface {
    match (kind, face) {
        (Kind::Input, Face::Ansi) => &vtables::IDIRECTINPUT8A,
        (Kind::Input, Face::Wide) => &vtables::IDIRECTINPUT8W,
        (Kind::Input, Face::Unknown) => &vtables::IDIRECTINPUT8_UNKNOWN,
        (Kind::Keyboard(_), Face::Ansi) => &vtables::IDIRECTINPUTDEVICE8A,
        (Kind::Keyboard(_), Face::Wide) => &vtables::IDIRECTINPUTDEVICE8W,
        (Kind::Keyboard(_), Face::Unknown) => &vtables::IDIRECTINPUTDEVICE8_UNKNOWN,
    }
}

/// `kind` の新しいオブジェクトを `face` のポインタで作り、出力先へ書いて DI_OK を返す。最後のエラーは、Windows が DLL の道筋を
/// 尋ねた跡の ERROR_INSUFFICIENT_BUFFER になる。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End` (尽きれば `Limit`)。出力先に書けなければ access violation
/// - 後: 参照 1 の新しいオブジェクトのポインタを `out` に書いて DI_OK、最後のエラーは ERROR_INSUFFICIENT_BUFFER @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, Va, Face, Kind) -> Result<Reply, End>)]
fn made(ctx: &mut Ctx<'_, '_, Dinput8>, out: Va, face: Face, kind: Kind) -> Result<Reply, End> {
    let addr = ctx.com_object(interface(kind, face))?;
    ctx.dll_mut().objects.insert(face, addr, kind);
    if let Err(reply) = ctx.write_or_raise(out, &addr.to_le_bytes())? {
        return Ok(reply);
    }
    ctx.fail(WinError::INSUFFICIENT_BUFFER, DI_OK)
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
fn refused(ctx: &mut Ctx<'_, '_, Dinput8>, out: Va, result: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(out, &[0; 4])? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// 新しいオブジェクトを求める GUID (集約しない)。
///
/// # 契約
/// - 拒む: 集約なら `End`。GUID を読めなければ access violation
/// - 後: `at` の GUID
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, Va, u32) -> Result<Result<[u8; 16], Reply>, End>)]
fn requested(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, at: Va, outer: u32) -> Result<Result<[u8; 16], Reply>, End> {
    if outer != 0 {
        return Err(unsupported(api, Dinput8Case::Aggregated));
    }
    ctx.read_or_raise(at)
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
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32, u32, Va, Va, u32)) -> Result<Reply, End>)]
fn direct_input8_create(ctx: &mut Ctx<'_, '_, Dinput8>, (instance, version, iid, out, outer): (u32, u32, Va, Va, u32)) -> Result<Reply, End> {
    const API: &str = "DirectInput8Create";
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let wanted = match requested(ctx, API, iid, outer)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let Some(face) = wanted_face(Kind::Input, wanted) else { return refused(ctx, out, E_NOINTERFACE) };
    if instance == 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
        return refused(ctx, out, DIERR_INVALIDPARAM);
    }
    if ctx.core().guest_image_at(instance).map(|(base, _, _)| base) != Some(instance) {
        return Err(unsupported(API, Dinput8Case::OtherInstance));
    }
    if let Some(failure) = version_failure(version) {
        ctx.set_last_error(WinError::INSUFFICIENT_BUFFER)?;
        return refused(ctx, out, failure);
    }
    made(ctx, out, face, Kind::Input)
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
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Dinput8>, (this, iid, out): (u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::QueryInterface";
    let kind = ctx.dll().objects.kind(this).ok_or(unsupported(API, Dinput8Case::NotObject))?;
    if iid.get() == 0 || out.get() == 0 {
        return Err(unsupported(API, Dinput8Case::NullInterfaceOut));
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let Some(face) = wanted_face(kind, wanted) else { return refused(ctx, out, E_NOINTERFACE) };
    let addr = match ctx.dll().objects.face(this, face) {
        Some(addr) => addr,
        None => {
            let addr = ctx.com_object(interface(kind, face))?;
            ctx.dll_mut().objects.add_face(this, face, addr)?;
            addr
        }
    };
    ctx.dll_mut().objects.add_ref(this, unsupported(API, Dinput8Case::NotObject))?;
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
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (u32,)) -> Result<Reply, End> {
    let refs = ctx.dll_mut().objects.add_ref(this, unsupported("IDirectInput8::AddRef", Dinput8Case::NotObject))?;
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
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (u32,)) -> Result<Reply, End> {
    match ctx.dll_mut().objects.release(this).ok_or(unsupported("IDirectInput8::Release", Dinput8Case::NotObject))? {
        Dropped::Left(left) => Ok(Reply::Return(left)),
        Dropped::Last(faces) => {
            for face in faces {
                ctx.free_com_object(face)?;
            }
            Ok(Reply::Return(0))
        }
    }
}

/// IDirectInput8::CreateDevice — 装置を作る。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタ、集約、システムのキーボードの他の dinput.h の決まった装置なら `End`。GUID を読めないか出力先に書けなければ access violation
/// - 後: GUID か出力先が NULL なら E_POINTER で最後のエラーは変えない。GUID_SysKeyboard は呼ばれた面と同じ A か W の新しい装置を書いて DI_OK。他の GUID は NULL を書いて DIERR_DEVICENOTREG で最後のエラーは 0 @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32, Va, Va, u32)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, Dinput8>, (this, device, out, outer): (u32, Va, Va, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::CreateDevice";
    if ctx.dll().objects.kind(this) != Some(Kind::Input) {
        return Err(unsupported(API, Dinput8Case::NotInput));
    }
    if device.get() == 0 || out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let wanted = match requested(ctx, API, device, outer)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    if wanted == KEYBOARD {
        let face = if ctx.dll().objects.face(this, Face::Wide) == Some(this) { Face::Wide } else { Face::Ansi };
        return made(ctx, out, face, Kind::Keyboard(Device::NEW));
    }
    if OTHER_DEVICES.into_iter().any(|data1| wanted == system_device(data1)) {
        return Err(unsupported(API, Dinput8Case::OtherDevice));
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    refused(ctx, out, DIERR_DEVICENOTREG)
}

/// IDirectInput8A::EnumDevices — つながった装置で呼び返しを呼ぶ。sake の機械にはゲームコントローラーがつながっていない。
///
/// # 契約
/// - 拒む: IDirectInput8 でないポインタ、[`enumeration`] の測っていない種類と旗なら `End`
/// - 後: 呼び返しが NULL か知らない旗なら DIERR_INVALIDPARAM で最後のエラーは変えない。ゲームコントローラーのつながったものは、呼び返しを呼ばずに DI_OK で最後のエラーは 0 @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn enum_devices(ctx: &mut Ctx<'_, '_, Dinput8>, (this, kind, callback, _context, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectInput8::EnumDevices";
    if ctx.dll().objects.kind(this) != Some(Kind::Input) {
        return Err(unsupported(API, Dinput8Case::NotInput));
    }
    match enumeration(kind, flags) {
        Enumeration::Unmeasured => Err(unsupported(API, Dinput8Case::OtherEnumeration)),
        Enumeration::Invalid => Ok(Reply::Return(DIERR_INVALIDPARAM)),
        Enumeration::Nothing if callback == 0 => Ok(Reply::Return(DIERR_INVALIDPARAM)),
        Enumeration::Nothing => ctx.fail(WinError::SUCCESS, DI_OK),
    }
}

/// 装置の状態を書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: 装置の状態
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, u32) -> Result<&mut Device, End>)]
fn device<'a>(ctx: &'a mut Ctx<'_, '_, Dinput8>, api: &'static str, this: u32) -> Result<&'a mut Device, End> {
    ctx.dll_mut().objects.device_mut(this).ok_or(unsupported(api, Dinput8Case::NotDevice))
}

/// IDirectInputDevice8::SetDataFormat — 状態の形を据える。
///
/// # 契約
/// - 拒む: 装置でないポインタ、`c_dfDIKeyboard` でない正しい形式なら `End`。形式を読めなければ access violation
/// - 後: NULL は E_POINTER、形の誤りは DIERR_INVALIDPARAM ([`header`])、取得していれば DIERR_ACQUIRED、`c_dfDIKeyboard` は据えて DI_OK。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 形式を読むために借りる。装置は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn set_data_format(ctx: &mut Ctx<'_, '_, Dinput8>, (this, format): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SetDataFormat";
    device(ctx, API, this)?;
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
    let objects = match header(words) {
        Header::Keyboard(objects) => objects,
        Header::Invalid => return Ok(Reply::Return(DIERR_INVALIDPARAM)),
        Header::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherDataFormat)),
    };
    for index in 0..=u8::MAX {
        let at = objects.wrapping_add(u32::from(index).wrapping_mul(OBJECT_SIZE));
        let [guid_at, offset, kind_word, flags] = match ctx.read_or_raise::<[u32; 4]>(Va::new(at))? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        let kind = match ctx.read_or_raise::<[u8; 16]>(Va::new(guid_at))? {
            Ok(kind) => kind,
            Err(reply) => return Ok(reply),
        };
        if kind != KEY || !is_key(index, [offset, kind_word, flags]) {
            return Err(unsupported(API, Dinput8Case::OtherDataFormat));
        }
    }
    let front = needs::front(ctx);
    Ok(Reply::Return(device(ctx, API, this)?.set_format(front)))
}

/// IDirectInputDevice8::SetCooperativeLevel — 取得の仕方とウィンドウを据える。
///
/// # 契約
/// - 拒む: 装置でないポインタ、[`level`] の測っていない旗、無いか親のあるウィンドウなら `End`
/// - 後: [`level`] の失敗の値、取得していれば DIERR_ACQUIRED、他は据えて DI_OK。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32, Hwnd, u32)) -> Result<Reply, End>)]
pub(super) fn set_cooperative_level(ctx: &mut Ctx<'_, '_, Dinput8>, (this, hwnd, flags): (u32, Hwnd, u32)) -> Result<Reply, End> {
    const API: &str = "IDirectInputDevice8::SetCooperativeLevel";
    device(ctx, API, this)?;
    let level = match level(hwnd, flags) {
        LevelAnswer::Set(level) => level,
        LevelAnswer::Fail(result) => return Ok(Reply::Return(result)),
        LevelAnswer::Unmeasured => return Err(unsupported(API, Dinput8Case::OtherCooperativeFlags)),
    };
    if hwnd.0 != 0 {
        needs::top_window(ctx, API, hwnd)?;
    }
    let front = needs::front(ctx);
    Ok(Reply::Return(device(ctx, API, this)?.set_level(front, level)))
}

/// IDirectInputDevice8::Acquire — 装置を取得する。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::acquire`] の答え @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取得した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32,)) -> Result<Reply, End>)]
pub(super) fn acquire(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (u32,)) -> Result<Reply, End> {
    let (front, keys) = (needs::front(ctx), needs::key_events(ctx));
    let answer = device(ctx, "IDirectInputDevice8::Acquire", this)?.acquire(front, keys);
    if answer.clears_error {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(answer.result))
}

/// IDirectInputDevice8::Unacquire — 装置を放す。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`
/// - 後: [`Device::unacquire`] の答え。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32,)) -> Result<Reply, End>)]
pub(super) fn unacquire(ctx: &mut Ctx<'_, '_, Dinput8>, (this,): (u32,)) -> Result<Reply, End> {
    let front = needs::front(ctx);
    Ok(Reply::Return(device(ctx, "IDirectInputDevice8::Unacquire", this)?.unacquire(front)))
}

/// IDirectInputDevice8::GetDeviceState — 今の状態を読む。
///
/// # 契約
/// - 拒む: 装置でないポインタなら `End`。書けない番地なら access violation
/// - 後: [`Device::readable`] の失敗の値なら何も書かない。読めれば、取得してから届いたキーの出来事だけの状態を書いて DI_OK。最後のエラーは変えない @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputfg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (u32, u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_device_state(ctx: &mut Ctx<'_, '_, Dinput8>, (this, size, data): (u32, u32, Va)) -> Result<Reply, End> {
    let front = needs::front(ctx);
    let since = match device(ctx, "IDirectInputDevice8::GetDeviceState", this)?.readable(front, size, STATE_LEN) {
        Ok(since) => since,
        Err(result) => return Ok(Reply::Return(result)),
    };
    let state = needs::keys_since(ctx, since);
    Ok(match ctx.write_or_raise(data, &state)? {
        Ok(()) => Reply::Return(DI_OK),
        Err(reply) => reply,
    })
}
