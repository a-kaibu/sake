//! IAudioClient の大きさ・遅れ・形式を答える関数。

use sake::win::args::{ComObject, ValueType};
use sake_winmm_core::wasapi::format::{Verdict, mix};
use sake_winmm_core::wasapi::stream::Stream;
use super::super::{E_INVALIDARG, E_POINTER, put, refuse};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use crate::{Winmm, needs};
use sake::win::Reply;
use super::*;

/// 用意した流れの値 `value` を `out` へ書く。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、書けない出力先なら `End`
/// - 後: 用意していなければ AUDCLNT_E_NOT_INITIALIZED、出力先が NULL なら E_POINTER、`value` の失敗はその答え。他は値を書いて S_OK @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::spec(fn<F>(&mut Ctx<Winmm>, &str, (ComObject, Va), F) -> Result<Reply, End>)]
pub(super) fn told<F: Fn(&Stream) -> Result<Vec<u8>, u32>>(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, (this, out): (ComObject, Va), value: F) -> Result<Reply, End> {
    let client = client(ctx, api, this.0)?;
    catch_up(ctx, client);
    let Some(stream) = current(ctx, client) else { return Ok(Reply::Return(NOT_INITIALIZED)) };
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    match value(stream) {
        Ok(bytes) => {
            put(ctx, api, out.get(), &bytes)?;
            Ok(Reply::Return(S_OK))
        }
        Err(refused) => Ok(Reply::Return(refused)),
    }
}

/// IAudioClient::GetBufferSize。
///
/// # 契約
/// - 拒む: [`told`] の拒むもの
/// - 後: 区画のフレームの数を [`told`] で書く @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub fn get_buffer_size(ctx: &mut Ctx<'_, '_, Winmm>, arguments: (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IAudioClient::GetBufferSize", arguments, |stream| Ok(stream.frames.to_le_bytes().to_vec()))
}

/// IAudioClient::GetStreamLatency。
///
/// # 契約
/// - 拒む: [`told`] の拒むもの
/// - 後: 0 を [`told`] で書く。二度目の Initialize を断った後は AUDCLNT_E_DEVICE_INVALIDATED @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub fn get_stream_latency(ctx: &mut Ctx<'_, '_, Winmm>, arguments: (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IAudioClient::GetStreamLatency", arguments, |stream| if stream.refused_again { Err(DEVICE_INVALIDATED) } else { Ok(vec![0; 8]) })
}

/// IAudioClient::GetCurrentPadding。
///
/// # 契約
/// - 拒む: [`told`] の拒むもの
/// - 後: 溜まっているフレームの数を [`told`] で書く @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub fn get_current_padding(ctx: &mut Ctx<'_, '_, Winmm>, arguments: (ComObject, Va)) -> Result<Reply, End> {
    told(ctx, "IAudioClient::GetCurrentPadding", arguments, |stream| Ok(stream.queued().to_le_bytes().to_vec()))
}

/// IAudioClient::IsFormatSupported。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、排他モード、読めないか測っていない形の形式、書けない出力先なら `End`
/// - 後: 近い形式の出力先が NULL なら E_POINTER。他は出力先に NULL を書いて、NULL の形式は E_POINTER、知らないモードは AUDCLNT_E_UNSUPPORTED_FORMAT、欄の食い違う形式は E_INVALIDARG、受け入れる形式は S_OK。混ぜる形式と違う周波数かチャンネルの数なら、混ぜる形式の新しい写しを書いて S_FALSE @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, ValueType, Va, Va)) -> Result<Reply, End>)]
pub fn is_format_supported(ctx: &mut Ctx<'_, '_, Winmm>, (this, mode, format, closest): (ComObject, ValueType, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::IsFormatSupported";
    client(ctx, API, this.0)?;
    if closest.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    if format.get() == 0 {
        return refuse(ctx, API, closest.get(), E_POINTER);
    }
    match mode.0 {
        SHARED => {}
        EXCLUSIVE => return Err(unsupported(API, WinmmCase::AudioExclusive)),
        _ => return refuse(ctx, API, closest.get(), UNSUPPORTED_FORMAT),
    }
    match read_format(ctx, API, format.get())?.verdict().map_err(|_| unsupported(API, WinmmCase::AudioFormat))? {
        Verdict::Accepted(_) => refuse(ctx, API, closest.get(), S_OK),
        Verdict::Broken => refuse(ctx, API, closest.get(), E_INVALIDARG),
        Verdict::Different => {
            let block = needs::task_block(ctx, API, &mix())?;
            put(ctx, API, closest.get(), &block.to_le_bytes())?;
            Ok(Reply::Return(S_FALSE))
        }
    }
}

/// IAudioClient::GetMixFormat。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。他は混ぜる形式の新しい写しを書いて S_OK で、プロセスで初めの問い合わせなら最後のエラーは 0 @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va)) -> Result<Reply, End>)]
pub fn get_mix_format(ctx: &mut Ctx<'_, '_, Winmm>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::GetMixFormat";
    client(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    let block = needs::task_block(ctx, API, &mix())?;
    put(ctx, API, out.get(), &block.to_le_bytes())?;
    if !core::mem::replace(&mut ctx.dll_mut().audio.mixed, true) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(S_OK))
}

/// IAudioClient::GetDevicePeriod。
///
/// # 契約
/// - 拒む: クライアントでないポインタ、書けない出力先なら `End`
/// - 後: 両方の出力先が NULL なら E_POINTER。他は NULL でない出力先に 10 ミリ秒を書いて S_OK @test(sake::guests wasapiclient::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub fn get_device_period(ctx: &mut Ctx<'_, '_, Winmm>, (this, usual, least): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioClient::GetDevicePeriod";
    client(ctx, API, this.0)?;
    if usual.get() == 0 && least.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    for out in [usual, least] {
        if out.get() != 0 {
            put(ctx, API, out.get(), &PERIOD.to_le_bytes())?;
        }
    }
    Ok(Reply::Return(S_OK))
}
