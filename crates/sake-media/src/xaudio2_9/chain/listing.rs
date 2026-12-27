//! 声に付ける効果の列の記述を読み、効果の周波数を決める。

use sake_num::{Absent, OrAbsent as _};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_xaudio2_core::effects::Object;
use sake_xaudio2_core::xapo::{descriptor_bytes, descriptors};
use sake_xaudio2_core::voice::{Kind, Voice};
use std::num::NonZeroU32;
use super::super::cases::Xaudio2Case;
use super::super::state::Xaudio2;
use super::*;

/// ゲストから読んだ、効果の列の記述。
pub(crate) struct Listed {
    /// 効果の番地 (NULL は `None`)。
    pub(super) effects: Vec<Option<Object>>,
    /// 初めに掛けるか。
    pub(super) enabled: Vec<bool>,
}

/// `chain` の XAUDIO2_EFFECT_CHAIN を読む。空の列は `None`。出力のチャンネルの数は `channels` でなければならない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, &str, Va, u16) -> Result<Result<Option<Listed>, Reply>, End>)]
pub(crate) fn listed(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, chain: Va, channels: u16) -> Result<Result<Option<Listed>, Reply>, End> {
    let [count, first] = match ctx.read_or_raise::<[u32; 2]>(chain)? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    if count == 0 {
        return Ok(Ok(None));
    }
    if count > LONGEST {
        return Err(unsupported(api, Xaudio2Case::EffectChain));
    }
    let process = ctx.process();
    let read = sake::win::abi::read_vec(process, ctx.env(), Va::new(first), host_len(descriptor_bytes(count)));
    let at = ctx.at();
    let bytes = match sake::win::abi::Guest::or_raise(read, at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut listed = Listed { effects: Vec::new(), enabled: Vec::new() };
    for [effect, enabled, outputs] in descriptors(&bytes) {
        if outputs != u32::from(channels) {
            // 音量メーターはチャンネルの数を変えられず、Windows は列を断る (guest/xaudiometer.golden の source.mono)。
            if ctx.dll().meters.contains_key(&effect) {
                return Ok(Err(Reply::Return(super::super::REFUSED)));
            }
            return Err(unsupported(api, Xaudio2Case::EffectChannels));
        }
        listed.effects.push(NonZeroU32::new(effect).map(Object));
        listed.enabled.push(enabled != 0);
    }
    Ok(Ok(Some(listed)))
}

/// 声の効果の扱う周波数: 混ぜる声と主の声は自分の周波数、ソース声は出力先の周波数 (周波数の変換の後の標本を扱う。
/// guest/xaudiofx.golden の converted)。送り先の無いソース声は自分の周波数。
#[flux_rs::spec(fn(&Ctx<Xaudio2>, u32, &Voice) -> Result<u32, End>)]
pub(crate) fn effect_rate(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, voice: &Voice) -> Result<u32, End> {
    let audio = &ctx.dll().instance(engine)?.engine;
    let rate = match voice.kind() {
        Kind::Source(source) => {
            let target = voice.sends().first().and_then(|send| audio.voice(send.to())).map(Voice::rate);
            target.absent(Absent::Omitted, source.format().rate())
        }
        Kind::Submix { .. } | Kind::Master => voice.rate(),
    };
    Ok(rate.hertz())
}
