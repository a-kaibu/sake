//! 駆動部の説明 (acmDriverDetailsA/W)。決まりは Windows 実機 (guest/dxsound.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。
//!
//! ANSI と UTF-16 の構造体は、語と HICON の後ろに同じ数の文字の欄が並ぶ。呼び手が cbStruct に書いた大きさまでを写す。

use super::Msacm32;
use super::driver::{AcmDriver, INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, touch};
use super::needs::{Text, driver_icon, text};
use crate::end::End;
use crate::guest::{Va, host_len, le_bytes};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Msacm32Case;
use crate::win::ctx::Ctx;

#[cfg(kani)]
mod proofs;

/// 説明の関数。
pub static APIS: [Api; 2] = [
    api!(Msacm32, "acmDriverDetailsA", acm_driver_details_a),
    api!(Msacm32, "acmDriverDetailsW", acm_driver_details_w),
];

/// MMSYSERR_ERROR。
const ERROR: u32 = 1;
/// acmDriverDetailsW が成功と答える、最も小さい cbStruct (fdwSupport の終わり)。
const WIDE_LEAST: u32 = 28;
/// szShortName・szLongName・szCopyright・szLicensing・szFeatures の文字の数。
const ROOMS: [u32; 5] = [32, 128, 80, 128, 512];
/// 五つの文字列の文字の数の和。
const LETTERS: u32 = {
    let [short, long, copyright, licensing, features] = ROOMS;
    short + long + copyright + licensing + features
};

/// 構造体のバイト数。
///
/// # 契約
/// - 後: 語と HICON の 40 バイトと、文字の欄 @kani(acm_details_sizes)
///
/// 篩型で絞らない: 決まった二つの数
#[flux_rs::spec(fn(Text) -> u32)]
const fn full(text: Text) -> u32 {
    match text {
        Text::Ansi => 40 + LETTERS,
        Text::Wide => 40 + LETTERS * 2,
    }
}

/// 駆動部 `driver` の説明の全てのバイト。cbStruct は `size`。
///
/// # 契約
/// - 拒む: 既定のコードページに直せない文字列なら `None`
/// - 後: cbStruct、語、HICON、五つの文字列。文字列の後ろは 0 @test(sake::guests dxsound::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 実機の語はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Ctx<Msacm32>, &AcmDriver, Text, u32) -> Option<Vec<u8>>)]
fn details(ctx: &Ctx<'_, '_, Msacm32>, driver: &AcmDriver, kind: Text, size: u32) -> Option<Vec<u8>> {
    let icon = if driver.icon { driver_icon() } else { 0 };
    let mut bytes = le_bytes(&[size]);
    bytes.extend(le_bytes(&driver.words));
    bytes.extend(le_bytes(&[icon]));
    for (name, room) in driver.texts.iter().zip(ROOMS) {
        bytes.extend(text(ctx, name, kind, host_len(room))?);
    }
    Some(bytes)
}

/// 説明を `out` へ写す。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: 読めないか書けない `out`、直せない文字列なら `api` の `End`
/// - 後: 四バイトに満たない cbStruct は MMSYSERR_INVALPARAM、他は cbStruct と構造体の大きさの小さい方までを写し、cbStruct をその大きさにして MMSYSERR_NOERROR。UTF-16 で [`WIDE_LEAST`] に満たなければ写した上で MMSYSERR_ERROR @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した後で最後のエラーを書けないことがある
///
/// 篩型で絞らない: 番地はどの値でも (書けなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, &AcmDriver, u32, Text) -> Result<Reply, End>)]
fn describe(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, driver: &AcmDriver, out: u32, kind: Text) -> Result<Reply, End> {
    let given: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(out)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    if given < 4 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let size = given.min(full(kind));
    let mut bytes = details(ctx, driver, kind, size).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?;
    bytes.truncate(host_len(size));
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), &bytes).or_unsupported(api, Msacm32Case::UnwritableOut)?;
    touch(ctx, driver)?;
    Ok(Reply::Return(if kind == Text::Wide && size < WIDE_LEAST { ERROR } else { NOERROR }))
}

/// acmDriverDetailsA。
///
/// # 契約
/// - 拒む: [`describe`] の拒むもの
/// - 後: 出力先が NULL なら MMSYSERR_INVALPARAM、知らない駆動部は MMSYSERR_INVALHANDLE、0 でない旗は MMSYSERR_INVALFLAG、他は [`describe`] の答え。開いた HACMDRIVER も受け取る @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した後で最後のエラーを書けないことがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_details_a(ctx: &mut Ctx<'_, '_, Msacm32>, (id, out, flags): (u32, u32, u32)) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let Some(driver) = ctx.dll().named(id) else { return Ok(Reply::Return(INVALHANDLE)) };
    if flags != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    describe(ctx, "acmDriverDetailsA", driver, out, Text::Ansi)
}

/// acmDriverDetailsW。
///
/// # 契約
/// - 拒む: [`describe`] の拒むもの
/// - 後: 知らない駆動部は MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM、0 でない旗は MMSYSERR_INVALFLAG、他は [`describe`] の答え @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写した後で最後のエラーを書けないことがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_driver_details_w(ctx: &mut Ctx<'_, '_, Msacm32>, (id, out, flags): (u32, u32, u32)) -> Result<Reply, End> {
    let Some(driver) = ctx.dll().named(id) else { return Ok(Reply::Return(INVALHANDLE)) };
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    if flags != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    describe(ctx, "acmDriverDetailsW", driver, out, Text::Wide)
}
