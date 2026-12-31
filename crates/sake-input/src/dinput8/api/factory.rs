//! DirectInput の面を作り、参照を数える。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Hinstance, Revision};
use sake_dinput_core::cases::Dinput8Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::Interface;
use super::super::Dinput8;
use sake_dinput_core::create::version_failure;
use sake_dinput_core::device::{DI_OK, DIERR_INVALIDPARAM};
use sake_dinput_core::ids::wanted_face;
use sake_dinput_core::object::{Edition, Face, Kind};
use super::super::{needs, vtables};
use crate::dinput::vtables as classic;
use sake::win::ole32::shared::Dropped;
use super::*;

/// `kind` のオブジェクトの `face` の仮想関数の表。
pub(super) const fn interface(kind: Kind, face: Face) -> &'static Interface {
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
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, Va, u32) -> Result<Reply, End>)]
pub(crate) fn refused(ctx: &mut Ctx<'_, '_, Dinput8>, out: Va, result: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(out, &[0; 4])? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// 新しいオブジェクトを求める GUID (集約しない)。
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, &str, Va, u32) -> Result<Result<[u8; 16], Reply>, End>)]
pub(super) fn requested(ctx: &mut Ctx<'_, '_, Dinput8>, api: &'static str, at: Va, outer: u32) -> Result<Result<[u8; 16], Reply>, End> {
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
/// - 失敗: 変えうる ctx — 読むために借りる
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
#[flux_rs::spec(fn(&mut Ctx<Dinput8>, (Hinstance, Revision, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(super) fn direct_input8_create(ctx: &mut Ctx<'_, '_, Dinput8>, (instance, version, iid, out, outer): (Hinstance, Revision, Va, Va, ComObject)) -> Result<Reply, End> {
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
        ctx.dll_mut().objects.add_face(this, face, addr).ok_or(sake::win::state("面を足す COM のオブジェクトが無い"))?;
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
