//! ddraw の表示の装置の列挙 (`DirectDrawEnumerateExA`)。
//!
//! Windows 実機 (guest/ddenumex.golden): 最初の装置 (GUID もモニターも NULL) を必ず渡し、
//! DDENUM_ATTACHEDSECONDARYDEVICES があって続ける答えなら、デスクトップに付いたモニターごとの装置を GUID とモニターつきで渡す。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::DdrawCase;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::ddraw::Ddraw;
use crate::win::user32::monitors::PRIMARY;
use super::api::{DD_OK, DDERR_INVALIDPARAMS, PRIMARY_NAME, primary_description};

/// 表示の装置の列挙の関数。
pub static APIS: [Api; 1] = [api!(Ddraw, "DirectDrawEnumerateExA", direct_draw_enumerate_ex_a)];

/// DDENUM_ATTACHEDSECONDARYDEVICES。
const ATTACHED: u32 = 1;
/// DDENUM_ATTACHEDSECONDARYDEVICES・DDENUM_DETACHEDSECONDARYDEVICES・DDENUM_NONDISPLAYDEVICES。
const KNOWN: u32 = 7;

/// モニターに付いた装置の GUID ({67685559-3106-11D0-B971-00AA00342F9F}。guest/ddenumex.golden の guid)。
const ATTACHED_GUID: [u8; 16] = [0x59, 0x55, 0x68, 0x67, 0x06, 0x31, 0xD0, 0x11, 0xB9, 0x71, 0x00, 0xAA, 0x00, 0x34, 0x2F, 0x9F];
/// モニターに付いた装置の説明 (参照機。IDirectDraw7::GetDeviceIdentifier の説明と同じ)。
const ATTACHED_DESCRIPTION: &[u8] = b"NVIDIA GeForce RTX 2080 Ti\0";
/// モニターに付いた装置の名前。
const ATTACHED_NAME: &[u8] = b"\\\\.\\DISPLAY1\0";

/// 旗 `flags` の列挙が、最初の装置の後にモニターに付いた装置を渡すか。
///
/// # 契約
/// - 拒む: 知らない旗があれば `None`
/// - 後: DDENUM_ATTACHEDSECONDARYDEVICES があれば真。切り離した装置と表示でない装置は参照機に無い @kani(ddraw_enumerate_flags) @test(sake::guests ddenumex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Option<bool>)]
pub(super) const fn lists_attached(flags: u32) -> Option<bool> {
    if flags & !KNOWN != 0 {
        return None;
    }
    Some(flags & ATTACHED != 0)
}

/// 装置の GUID `guid` が、参照機の一つの装置を指すか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 全て 0 (最初の装置) か、列挙がモニターに付いた装置に渡す GUID なら真 @kani(ddraw_two_guids_name_the_display)
///
/// 篩型で絞らない: GUID はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[u8; 16]) -> bool)]
pub(super) const fn names_display(guid: &[u8; 16]) -> bool {
    let guid = u128::from_le_bytes(*guid);
    guid == 0 || guid == u128::from_le_bytes(ATTACHED_GUID)
}

/// 作る DirectDraw 本体の装置の GUID の番地 `driver` が、参照機の一つの装置を指すか。
///
/// # 契約
/// - 拒む: DDCREATE_HARDWAREONLY (1)・DDCREATE_EMULATIONONLY (2)、読めない GUID なら `End`
/// - 後: NULL か全て 0 の GUID (最初の装置) か、列挙がモニターに付いた装置に渡す GUID なら真 @test(sake::guests ddenumex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32) -> Result<bool, End>)]
pub(super) fn is_display(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, driver: u32) -> Result<bool, End> {
    match driver {
        0 => Ok(true),
        1 | 2 => Err(unsupported(api, DdrawCase::OtherDisplayDevice)),
        _ => {
            let bytes = super::api::read_in(ctx, api, driver, 16)?;
            Ok(names_display(bytes.first_chunk().ok_or(crate::win::state("装置の GUID の長さ"))?))
        }
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: 呼び返しが NULL か知らない旗なら DDERR_INVALIDPARAMS。他は GUID とモニターが NULL の最初の装置を、[`lists_attached`] で続ける答えならモニターに付いた装置も渡し、答えに関わらず DD_OK。最後のエラーは変えない @test(sake::guests ddenumex::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (u32, u32, u32)) -> Result<Reply, End>)]
fn direct_draw_enumerate_ex_a(ctx: &mut Ctx<'_, '_, Ddraw>, (callback, context, flags): (u32, u32, u32)) -> Result<Reply, End> {
    let (Some(attached), true) = (lists_attached(flags), callback != 0) else {
        return Ok(Reply::Return(DDERR_INVALIDPARAMS));
    };
    let description = primary_description(ctx.core().code_page);
    let args = vec![Arg::Value(0), Arg::Block(description.to_vec()), Arg::Block(PRIMARY_NAME.to_vec()), Arg::Value(context), Arg::Value(0)];
    let then = if attached { Then::DDrawAttached { target: callback, context } } else { Then::Value(DD_OK) };
    Ok(Reply::Call(Callback { target: callback, args, then }))
}

/// 最初の装置の呼び返しが `result` で戻った後。
///
/// # 契約
/// - 後: 続ける答え (0 でない) ならモニターに付いた装置を渡して、その答えに関わらず DD_OK。止める答えなら DD_OK @test(sake::guests ddenumex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (渡すだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Reply)]
pub(in crate::win) fn primary_returned(target: u32, context: u32, result: u32) -> Reply {
    if result == 0 {
        return Reply::Return(DD_OK);
    }
    let args = vec![Arg::Block(ATTACHED_GUID.to_vec()), Arg::Block(ATTACHED_DESCRIPTION.to_vec()), Arg::Block(ATTACHED_NAME.to_vec()), Arg::Value(context), Arg::Value(PRIMARY)];
    Reply::Call(Callback { target, args, then: Then::Value(DD_OK) })
}
