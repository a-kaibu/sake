//! IAudioClient の大きさ・遅れ・溜まりを答える関数。

use sake_winmm_core::wasapi::stream::Stream;
use sake::win::args::ComObject;
use super::super::{E_POINTER, put};
use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use crate::Winmm;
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
