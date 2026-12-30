//! 自前のドライバを開く・閉じる・詳細を尋ねる。

use sake_msacm32_core::host::local_part;
use sake_num::{Absent, OrAbsent as _};
use super::super::Msacm32;
use super::super::driver::{INVALFLAG, INVALPARAM};
use sake_msacm32_core::format::TAG_PCM;
use sake_msacm32_core::describe::Text;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use super::*;

/// acmDriverOpen の、足した駆動部の答え。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部でなければ `None`、他は [`manage::open`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32) -> Result<Option<Reply>, End>)]
pub(crate) fn open(ctx: &mut Ctx<'_, '_, Msacm32>, id: u32, out: u32) -> Result<Option<Reply>, End> {
    let state = &ctx.dll().handles;
    let found = state.own_listed(id).and_then(|serial| state.added.get(&serial).map(|added| (serial, added.whom)));
    let Some((serial, whom)) = found else { return Ok(None) };
    start(ctx, Operation::Open { serial, whom, out }).map(Some)
}

/// acmDriverClose の、足した駆動部の答え。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部の HACMDRIVER でなければ `None`、0 でない旗は MMSYSERR_INVALFLAG、他は DRV_CLOSE を送って閉じる @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32) -> Result<Option<Reply>, End>)]
pub(crate) fn close(ctx: &mut Ctx<'_, '_, Msacm32>, handle: u32, flags: u32) -> Result<Option<Reply>, End> {
    let Some(open) = ctx.dll().handles.opened_own.get(&handle).copied() else { return Ok(None) };
    if flags != 0 {
        return Ok(Some(Reply::Return(INVALFLAG)));
    }
    start(ctx, Operation::Close { handle, whom: open.whom }).map(Some)
}

/// acmDriverDetailsA/W の、足した駆動部の答え。
///
/// # 契約
/// - 拒む: 読めない `out` は `Unsupported`。[`start`] の拒むもの
/// - 後: 足した駆動部でなければ `None`、0 でない旗は MMSYSERR_INVALFLAG、四バイトに満たない cbStruct は MMSYSERR_INVALPARAM、他は駆動部に聞いた説明 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, (u32, u32, u32), Text) -> Result<Option<Reply>, End>)]
pub(crate) fn describe(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, (id, out, flags): (u32, u32, u32), kind: Text) -> Result<Option<Reply>, End> {
    let Some((whom, local)) = ctx.dll().handles.own_named(id).map(|added| (added.whom, local_part(added.support))) else { return Ok(None) };
    if flags != 0 {
        return Ok(Some(Reply::Return(INVALFLAG)));
    }
    let Some(size) = super::super::details::room(ctx, api, out, kind)? else { return Ok(Some(Reply::Return(INVALPARAM))) };
    start(ctx, Operation::Details { whom, local, out, size, kind }).map(Some)
}

/// acmFormatTagDetailsA/W の、足した駆動部の答え。引数の検めは済んでいる。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 足した駆動部が答えないなら `None`、他は ACMDM_FORMATTAG_DETAILS の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32), (u32, u32), Text) -> Result<Option<Reply>, End>)]
pub(crate) fn describe_tag(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, out, flags): (u32, u32, u32), (index, tag): (u32, u32), kind: Text) -> Result<Option<Reply>, End> {
    const LARGEST: u32 = 2;
    let state = &ctx.dll().handles;
    let pick = if handle != 0 {
        state.own_opened(handle).map(Pick::Own).absent(Absent::NotFound, Pick::Other)
    } else if flags == LARGEST {
        state.largest_describer(tag)
    } else {
        state.describer(tag)
    };
    let Pick::Own(whom) = pick else { return Ok(None) };
    start(ctx, Operation::Tag { whom, index, tag, flags, out, kind }).map(Some)
}

/// 元の形式の WAVEFORMATEX のバイト数。
///
/// # 契約
/// - 拒む: 読めなければ `api` の `End`
/// - 後: 種類の番号と、PCM は 16、他は cbSize を足したバイト数 @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<(u32, u32), End>)]
pub(super) fn shape(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, at: u32) -> Result<(u32, u32), End> {
    let tag = short(ctx, api, at)?;
    if tag == u32::from(TAG_PCM) {
        return Ok((tag, 16));
    }
    Ok((tag, short(ctx, api, at.wrapping_add(16))?.saturating_add(18)))
}
