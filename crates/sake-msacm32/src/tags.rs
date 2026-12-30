//! 形式の種類の説明 (acmFormatTagDetailsA/W)。決まりは Windows 実機 (guest/dxsound.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。

use sake_msacm32_core::describe::tag::{Asked, Query, anywhere, bytes, of, query, size as full};
use sake::win::args::{AcmHandle, Flags};
use super::{Msacm32, own};
use super::driver::{INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, load, touch};
use sake_msacm32_core::describe::Text;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// 形式の種類の関数。
pub static APIS: [Api; 2] = [
    api!(Msacm32, "acmFormatTagDetailsA", acm_format_tag_details_a, loads Unmeasured),
    api!(Msacm32, "acmFormatTagDetailsW", acm_format_tag_details_w, loads Unmeasured),
];

/// 引数を検めて答える。
///
/// # 契約
/// - 拒む: 読めないか書けない `out`、直せない文字列なら `api` の `End`
/// - 後: NULL の `out` と小さい cbStruct は MMSYSERR_INVALPARAM、[`query`] の拒む旗はその答え、番号 0 の形式を聞けば MMSYSERR_INVALPARAM、知らない駆動部は MMSYSERR_INVALHANDLE。駆動部が NULL なら番号では聞けず (MMSYSERR_INVALHANDLE)、形式は PCM の変換を初めに探し、最も大きいものは全ての駆動部から選ぶ。扱う駆動部の無い形式は ACMERR_NOTPOSSIBLE で、最も大きいものだけは [`NONE_LARGEST`]。他は語と名前を書いて MMSYSERR_NOERROR @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーか `out` を書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, Text, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
fn describe(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, kind: Text, (handle, out, flags): (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let size: u32 = abi::read_value(ctx.process(), ctx.env(), out).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    if size < full(kind) {
        return Ok(Reply::Return(INVALPARAM));
    }
    let query = match query(flags.0) {
        Ok(query) => query,
        Err(answer) => return Ok(Reply::Return(answer)),
    };
    let [index, tag]: [u32; 2] = abi::read_value(ctx.process(), ctx.env(), out.wrapping_add(4)).or_unsupported(api, Msacm32Case::UnreadableArgs)?;
    if query == Query::Tag && tag == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let state = &ctx.dll().handles;
    let driver = state.opened(handle.0);
    if driver.is_none() && (handle.0 != 0 || query == Query::Index) && !state.opened_own.contains_key(&handle.0) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    load(ctx)?;
    if let Some(reply) = own::describe_tag(ctx, (handle.0, out.get(), flags.0), (index, tag), kind)? {
        return Ok(reply);
    }
    let row = if let Some(driver) = driver {
        let row = of(driver, query, Asked { index, tag });
        if row.is_some() || query != Query::Tag {
            touch(ctx, driver)?;
        }
        row
    } else {
        ctx.set_last_error(WinError::SUCCESS)?;
        anywhere(query, tag)
    };
    let Some(row) = row else { return Ok(Reply::Return(NOTPOSSIBLE)) };
    let told = bytes(ctx.view().core.code_page, row, kind).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?;
    abi::write_bytes(ctx.process(), ctx.env(), out.wrapping_add(4), &told).or_unsupported(api, Msacm32Case::UnwritableOut)?;
    Ok(Reply::Return(NOERROR))
}

/// acmFormatTagDetailsA。
///
/// # 契約
/// - 拒む: [`describe`] の拒むもの
/// - 後: [`describe`] の答えで、名前は既定の ANSI のコードページ @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests dxsound::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーか出力先を書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
fn acm_format_tag_details_a(ctx: &mut Ctx<'_, '_, Msacm32>, args: (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    describe(ctx, "acmFormatTagDetailsA", Text::Ansi, args)
}

/// acmFormatTagDetailsW。
///
/// # 契約
/// - 拒む: [`describe`] の拒むもの
/// - 後: [`describe`] の答えで、名前は UTF-16 @test(sake::guests acmadmin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーか出力先を書いた後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Flags)) -> Result<Reply, End>)]
fn acm_format_tag_details_w(ctx: &mut Ctx<'_, '_, Msacm32>, args: (AcmHandle, Va, Flags)) -> Result<Reply, End> {
    describe(ctx, "acmFormatTagDetailsW", Text::Wide, args)
}
