//! 声の効果 (XAPO) の方法。

use sake_xaudio2_core::args::{VoiceRef};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_xaudio2_core::effects::Leaving;
use sake_xaudio2_core::engine::Caller;

use super::cases::Xaudio2Case;
use super::chain::{self, After};
use super::state::{Generation, Xaudio2, caller, voice};
use super::{REFUSED, S_OK};

/// IXAudio2Voice::SetEffectChain — NULL は効果を外して S_OK。数が 0 の列と知らせの中は断る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn set_effect_chain(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), list): (VoiceRef, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2Voice::SetEffectChain";
    let (engine, found) = voice(ctx, API, this)?;
    let channels = found.channels().count();
    if caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(REFUSED));
    }
    let old = chain::opened(ctx, engine, this)?;
    if list.get() == 0 {
        if old.is_empty() {
            return Ok(Reply::Return(S_OK));
        }
        return chain::start(ctx, (engine, this), (Leaving::Replaced, old), None, After::Set);
    }
    supported(ctx, API, engine)?;
    match chain::listed(ctx, API, list, channels)? {
        Ok(None) => Ok(Reply::Return(REFUSED)),
        Ok(Some(listed)) => chain::start(ctx, (engine, this), (Leaving::Replaced, old), Some(listed), After::Set),
        Err(reply) => Ok(reply),
    }
}

/// 効果を扱わないエンジン (2.7) なら止める。
pub(super) fn supported(ctx: &Ctx<'_, '_, Xaudio2>, api: &'static str, engine: u32) -> Result<(), End> {
    if ctx.dll().instance(engine)?.generation == Generation::Current { Ok(()) } else { Err(unsupported(api, Xaudio2Case::LegacyEffect)) }
}
