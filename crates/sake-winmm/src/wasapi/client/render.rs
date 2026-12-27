//! IAudioRenderClient の入れ物を渡して返す関数。

use sake::win::args::{ComObject, DataLength, Flags};
use sake_winmm_core::wasapi::stream::{Lent, Returned};
use super::super::{E_INVALIDARG, E_POINTER, Thing, put, refuse, thing};
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use crate::Winmm;
use sake::win::{Reply, state};
use super::*;

/// 出力の面 `this` のクライアント。
///
/// # 契約
/// - 拒む: 出力の面でなければ `api` の `End`
/// - 後: 出力の面を渡したクライアント @test(sake::guests wasapirender::the_default_host_matches_windows)
pub(super) fn rendered(ctx: &Ctx<'_, '_, Winmm>, api: &'static str, this: u32) -> Result<u32, End> {
    match thing(ctx, api, this)? {
        (_, Thing::Render(client)) => Ok(client),
        _ => Err(unsupported(api, WinmmCase::AudioNotObject)),
    }
}

/// IAudioRenderClient::GetBuffer。
///
/// # 契約
/// - 拒む: 出力の面でないポインタ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら E_POINTER。貸してあれば AUDCLNT_E_OUT_OF_ORDER、空きより多ければ AUDCLNT_E_BUFFER_TOO_LARGE で NULL を書く。0 フレームは NULL を書いて S_OK。他は区画の先頭を書いて S_OK (前に置いた中身は残る) @test(sake::guests wasapirender::the_default_host_matches_windows) @test(sake::guests wasapiface::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, DataLength, Va)) -> Result<Reply, End>)]
pub fn get_buffer(ctx: &mut Ctx<'_, '_, Winmm>, (this, frames, out): (ComObject, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IAudioRenderClient::GetBuffer";
    let client = rendered(ctx, API, this.0)?;
    if out.get() == 0 {
        return Ok(Reply::Return(E_POINTER));
    }
    catch_up(ctx, client);
    let stream = current(ctx, client).ok_or(state("出力の面の流れが無い"))?;
    let base = Va::new(stream.base);
    match stream.borrow(frames.0) {
        Lent::Already => refuse(ctx, API, out.get(), OUT_OF_ORDER),
        Lent::Nothing => refuse(ctx, API, out.get(), S_OK),
        Lent::TooMany => refuse(ctx, API, out.get(), BUFFER_TOO_LARGE),
        Lent::Whole => {
            put(ctx, API, out.get(), &base.get().to_le_bytes())?;
            Ok(Reply::Return(S_OK))
        }
    }
}

/// IAudioRenderClient::ReleaseBuffer。
///
/// # 契約
/// - 拒む: 出力の面でないポインタ、測っていない旗、読めない区画なら `End`
/// - 後: 貸していなければ、0 フレームは S_OK、他は AUDCLNT_E_OUT_OF_ORDER。貸してあれば、旗 4 は E_INVALIDARG、貸した数より多ければ AUDCLNT_E_INVALID_SIZE で、貸したまま。他は区画の頭の `frames` フレーム (無音の旗なら無音) を溜まりに足して S_OK @test(sake::guests wasapirender::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (ComObject, DataLength, Flags)) -> Result<Reply, End>)]
pub fn release_buffer(ctx: &mut Ctx<'_, '_, Winmm>, (this, frames, flags): (ComObject, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "IAudioRenderClient::ReleaseBuffer";
    let client = rendered(ctx, API, this.0)?;
    let known = match flags.0 {
        0 | SILENT => true,
        4 => false,
        _ => return Err(unsupported(API, WinmmCase::AudioReleaseFlags)),
    };
    catch_up(ctx, client);
    let stream = current(ctx, client).ok_or(state("出力の面の流れが無い"))?;
    let frames = match stream.finish(frames.0, known) {
        Returned::BadFlags => return Ok(Reply::Return(E_INVALIDARG)),
        Returned::NotLent => return Ok(Reply::Return(OUT_OF_ORDER)),
        Returned::TooMany => return Ok(Reply::Return(INVALID_SIZE)),
        Returned::Taken(frames) => frames,
    };
    let (base, size) = (Va::new(stream.base), stream.layout.bytes(frames).ok_or(state("音の区画の大きさ"))?);
    let bytes = if flags.0 == SILENT {
        None
    } else {
        let len = usize::try_from(size).map_err(|_| state("音の長さ"))?;
        Some(abi::read_vec(ctx.process(), ctx.env(), base, len).or_unsupported(API, WinmmCase::UnreadableAudioArgument)?)
    };
    let stream = ctx.dll_mut().audio.streams.get_mut(&client).ok_or(state("出力の面の流れが無い"))?;
    stream.append(frames, bytes.as_deref());
    Ok(Reply::Return(S_OK))
}
