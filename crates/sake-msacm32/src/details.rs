//! 駆動部の説明 (acmDriverDetailsA/W)。決まりは Windows 実機 (guest/dxsound.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。
//!
//! ANSI と UTF-16 の構造体は、語と HICON の後ろに同じ数の文字の欄が並ぶ。呼び手が cbStruct に書いた大きさまでを写す。

use sake_msacm32_core::describe::driver::{Head, details, size as full};
use sake::win::args::{AcmHandle, Flags};
use super::{Msacm32, own};
use super::driver::{AcmDriver, INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, touch};
use sake_msacm32_core::describe::Text;
use super::needs::driver_icon;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;

/// 説明の関数。
pub static APIS: [Api; 2] = [
    api!(Msacm32, "acmDriverDetailsA", acm_driver_details_a, loads Unmeasured),
    api!(Msacm32, "acmDriverDetailsW", acm_driver_details_w, loads Unmeasured),
];

/// MMSYSERR_ERROR。
const ERROR: u32 = 1;
/// acmDriverDetailsW が成功と答える、最も小さい cbStruct (fdwSupport の終わり)。
const WIDE_LEAST: u32 = 28;

/// 説明を `out` へ写す。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: 読めないか書けない `out`、直せない文字列なら `api` の `End`
/// - 後: 四バイトに満たない cbStruct は MMSYSERR_INVALPARAM、他は cbStruct と構造体の大きさの小さい方までを写し、cbStruct をその大きさにして MMSYSERR_NOERROR。UTF-16 で [`WIDE_LEAST`] に満たなければ写した上で MMSYSERR_ERROR @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写した後で最後のエラーを書けないことがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, &AcmDriver, u32, Text) -> Result<Reply, End>)]
fn describe(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, driver: &AcmDriver, out: u32, kind: Text) -> Result<Reply, End> {
    let Some(size) = room(ctx, api, out, kind)? else { return Ok(Reply::Return(INVALPARAM)) };
    let bytes = details(ctx.view().core.code_page, driver, kind, Head { size, icon: driver_icon() }).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?;
    let reply = hand(ctx, api, out, bytes, size, kind)?;
    touch(ctx, driver)?;
    Ok(reply)
}

/// `out` の cbStruct から、写すバイト数。
///
/// # 契約
/// - 拒む: 読めない `out` なら `api` の `End`
/// - 後: 四バイトに満たない cbStruct は `None`、他は cbStruct と構造体の大きさの小さい方 @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, Text) -> Result<Option<u32>, End>)]
pub(super) fn room(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, out: u32, kind: Text) -> Result<Option<u32>, End> {
    let given: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(out)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    Ok((given >= 4).then_some(given.min(full(kind))))
}

/// 説明 `bytes` の初めの `size` バイトを写す。
///
/// # 契約
/// - 拒む: 書けない `out` なら `api` の `End`
/// - 後: MMSYSERR_NOERROR。UTF-16 で [`WIDE_LEAST`] に満たなければ写した上で MMSYSERR_ERROR @test(sake::guests acmedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, Vec<u8>, u32, Text) -> Result<Reply, End>)]
pub(super) fn hand(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, out: u32, mut bytes: Vec<u8>, size: u32, kind: Text) -> Result<Reply, End> {
    bytes.truncate(host_len(size));
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(api, Msacm32Case::UnwritableOut)?;
    Ok(Reply::Return(if kind == Text::Wide && size < WIDE_LEAST { ERROR } else { NOERROR }))
}

/// acmDriverDetailsA。
///
/// # 契約
/// - 拒む: [`describe`] の拒むもの
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、知らない駆動部は MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は [`describe`] の答え。開いた HACMDRIVER も受け取る @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写した後で最後のエラーを書けないことがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
fn acm_driver_details_a(ctx: &mut Ctx<'_, '_, Msacm32>, (id, out, flags): (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if let Some(reply) = own::describe(ctx, "acmDriverDetailsA", (id.0, out.get(), flags.0), Text::Ansi)? {
        return Ok(reply);
    }
    let Some(driver) = ctx.dll().handles.named(id.0) else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags.0 != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    describe(ctx, "acmDriverDetailsA", driver, out.get(), Text::Ansi)
}

/// acmDriverDetailsW。
///
/// # 契約
/// - 拒む: [`describe`] の拒むもの
/// - 後: 知らない駆動部は MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM、0 でない旗は MMSYSERR_INVALFLAG、他は [`describe`] の答え @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写した後で最後のエラーを書けないことがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
fn acm_driver_details_w(ctx: &mut Ctx<'_, '_, Msacm32>, (id, out, flags): (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    if out.get() != 0
        && let Some(reply) = own::describe(ctx, "acmDriverDetailsW", (id.0, out.get(), flags.0), Text::Wide)?
    {
        return Ok(reply);
    }
    let known = ctx.dll().handles.own_id(id.0).is_some();
    let driver = ctx.dll().handles.named(id.0);
    if driver.is_none() && !known {
        return Ok(Reply::Return(INVALHANDLE));
    }
    let Some(driver) = driver.filter(|_| out.get() != 0) else { return Ok(Reply::Return(INVALPARAM)) };
    if flags.0 != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    describe(ctx, "acmDriverDetailsW", driver, out.get(), Text::Wide)
}
