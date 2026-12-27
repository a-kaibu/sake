//! 声を作る IXAudio2 の方法と、送り先の列の読み込み。

mod mastering;
pub(super) use self::mastering::{create_mastering_voice, create_mastering_voice_legacy, mastered};
use super::args::{ChannelCount, EngineRef, ProcessingStage, SampleRate, VoiceCallbackRef, VoiceFlags};
use sake::end::End;
use sake::guest::{Item, Va};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, guid, with_data1};
use sake_xaudio2_core::engine::{Sender, SendsError, Target};
use sake_xaudio2_core::adpcm::Adpcm;
use sake_xaudio2_core::format::{Compression, EXTENSIBLE, Format, Speakers, Verdict, Wave, Wide};
use sake_xaudio2_core::units::{Channels, Rate, Ratio};
use sake_xaudio2_core::voice::{Kind, Listener, Send, SendFiltering, Source, Voice, VoiceId};

use super::cases::Xaudio2Case;
use super::chain::{self, After};
use super::effects;
use sake_xaudio2_core::effects::Leaving;
use super::state::{Generation, Xaudio2, caller, owner, time};
use super::{REFUSED, S_OK, vtables};
use sake_xaudio2_core::engine::Caller;

/// XAUDIO2_VOICE_NOPITCH。
pub(super) const NO_PITCH: u32 = 2;
/// XAUDIO2_VOICE_NOSRC。
pub(super) const NO_SRC: u32 = 4;
/// XAUDIO2_VOICE_USEFILTER。
pub(super) const USE_FILTER: u32 = 8;
/// XAUDIO2_SEND_USEFILTER。
const SEND_USE_FILTER: u32 = 0x80;
/// 混ぜる声の、説明の無い旗。
const SUBMIX_MORE: u32 = 0x400;
/// 主の声の、音の種類 (AUDIO_STREAM_CATEGORY) の数。
const CATEGORIES: u32 = 12;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 番地の WAVEFORMATEX と、WAVE_FORMAT_EXTENSIBLE ならその後ろの欄。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va) -> Result<Result<Wave, Reply>, End>)]
fn wave_at(ctx: &mut Ctx<'_, '_, Xaudio2>, at: Va) -> Result<Result<Wave, Reply>, End> {
    let [t0, t1, c0, c1, r0, r1, r2, r3, a0, a1, a2, a3, l0, l1, b0, b1, x0, x1] = match ctx.read_or_raise::<[u8; 18]>(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let mut wave = Wave {
        tag: u16::from_le_bytes([t0, t1]),
        channels: u16::from_le_bytes([c0, c1]),
        rate: u32::from_le_bytes([r0, r1, r2, r3]),
        average: u32::from_le_bytes([a0, a1, a2, a3]),
        align: u16::from_le_bytes([l0, l1]),
        bits: u16::from_le_bytes([b0, b1]),
        extra: u16::from_le_bytes([x0, x1]),
        wide: None,
        adpcm: None,
    };
    // Microsoft ADPCM (wFormatTag 2) の後ろの欄。
    if wave.tag == 2 && wave.extra == 32 {
        let [f0, f1, n0, n1] = match ctx.read_or_raise::<[u8; 4]>(at.wrapping_add(18))? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(Err(reply)),
        };
        let pairs = match ctx.read_or_raise::<[u8; 28]>(at.wrapping_add(22))? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(Err(reply)),
        };
        wave.adpcm = Some(Adpcm { frames: u16::from_le_bytes([f0, f1]), count: u16::from_le_bytes([n0, n1]), pairs: pairs_of(pairs) });
    }
    if wave.tag == EXTENSIBLE {
        let ([_, _, v0, v1, m0, m1, m2, m3], subtype) = match extension_at(ctx, at)? {
            Ok(extension) => extension,
            Err(reply) => return Ok(Err(reply)),
        };
        wave.wide = Some(Wide { valid: u16::from_le_bytes([v0, v1]), mask: u32::from_le_bytes([m0, m1, m2, m3]), kind: tag_of(subtype) });
    }
    Ok(Ok(wave))
}

/// WAVEFORMATEXTENSIBLE の後ろの欄: cbSize から配置までの 8 バイトと、形式の GUID。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va) -> Result<Result<([u8; 8], [u8; 16]), Reply>, End>)]
pub(super) fn extension_at(ctx: &mut Ctx<'_, '_, Xaudio2>, at: Va) -> Result<Result<([u8; 8], [u8; 16]), Reply>, End> {
    let head = match ctx.read_or_raise::<[u8; 8]>(at.wrapping_add(16))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(match ctx.read_or_raise::<[u8; 16]>(at.wrapping_add(24))? {
        Ok(subtype) => Ok((head, subtype)),
        Err(reply) => Err(reply),
    })
}

/// 並んだ 7 組の係数。
fn pairs_of(bytes: [u8; 28]) -> [[i16; 2]; 7] {
    let mut pairs = [[0i16; 2]; 7];
    let halves = bytes.as_chunks::<2>().0.iter().map(|two| i16::from_le_bytes(*two));
    for (half, value) in pairs.iter_mut().flatten().zip(halves) {
        *half = value;
    }
    pairs
}

/// 形式の番号の GUID (KSDATAFORMAT_SUBTYPE: {番号-0000-0010-8000-00AA00389B71}) なら、その番号。
fn tag_of(subtype: [u8; 16]) -> Option<u16> {
    let [low, high, ..] = subtype;
    let tag = u16::from_le_bytes([low, high]);
    (subtype == with_data1(guid(0x00000000_0000_0010_8000_00AA00389B71), u32::from(tag))).then_some(tag)
}

/// 送り先の列 `list` を読んで確かめる。NULL なら主の声だけ。受けない列は XAUDIO2_E_INVALID_CALL の答え。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, &str, Va, u32, Sender) -> Result<Result<Vec<Send>, Reply>, End>)]
pub(super) fn sends_at(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, list: Va, engine: u32, sender: Sender) -> Result<Result<Vec<Send>, Reply>, End> {
    let refused = Ok(Err(Reply::Return(REFUSED)));
    let mut targets = Vec::new();
    if list.get() != 0 {
        let [count, first] = match ctx.read_or_raise::<[u32; 2]>(list)? {
            Ok(words) => words,
            Err(reply) => return Ok(Err(reply)),
        };
        // 同じ声へは二度送れないので、声の数より多い列は受けない。
        let voices = ctx.dll().instance(engine)?.engine.count();
        if !usize::try_from(count).is_ok_and(|count| count <= voices) {
            return refused;
        }
        for index in 0..count {
            let [flags, to] = match ctx.read_or_raise::<[u32; 2]>(Va::new(first).item(Item { index, size: 8 }))? {
                Ok(words) => words,
                Err(reply) => return Ok(Err(reply)),
            };
            if flags & !SEND_USE_FILTER != 0 {
                return refused;
            }
            let filtering = if flags == 0 { SendFiltering::Without } else { SendFiltering::With };
            targets.push(Target { to: VoiceId(to), filtering });
        }
    }
    let asked = (list.get() != 0).then_some(targets.as_slice());
    match ctx.dll().instance(engine)?.engine.sends(sender, asked) {
        Ok(sends) => Ok(Ok(sends)),
        Err(SendsError::Refused) => refused,
        Err(SendsError::NotVoice) => Err(unsupported(api, Xaudio2Case::NotVoice)),
    }
}

/// 声を作って出力先に書き、覚える。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, Va, &Interface, Voice) -> Result<Result<u32, Reply>, End>)]
fn keep(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, out: Va, interface: &'static Interface, voice: Voice) -> Result<Result<u32, Reply>, End> {
    let made = ctx.com_object(interface)?;
    if let Err(reply) = ctx.write_or_raise(out, &made.to_le_bytes())? {
        return Ok(Err(reply));
    }
    let now = time(ctx);
    ctx.dll_mut().voices.insert(made, engine);
    ctx.dll_mut().instance_mut(engine)?.engine.add(VoiceId(made), voice, now);
    Ok(Ok(made))
}

/// IXAudio2::CreateSourceVoice。知らせの中と、受けない引数は XAUDIO2_E_INVALID_CALL で出力先を残す。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, Va, Va, VoiceFlags, f32, VoiceCallbackRef, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_source_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), out, wave, VoiceFlags(flags), most, VoiceCallbackRef(callback), list, chain): (EngineRef, Va, Va, VoiceFlags, f32, VoiceCallbackRef, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2::CreateSourceVoice";
    let engine = owner(ctx, API, this)?;
    // 比の上限は 1/1024 から 1024 (XAUDIO2_MIN_FREQ_RATIO、XAUDIO2_MAX_FREQ_RATIO)。
    let most = Ratio::new(most);
    let Some(most) = most.filter(|_| caller(ctx, engine) == Ok(Caller::Other) && out.get() != 0 && wave.get() != 0 && flags & !(NO_PITCH | NO_SRC | USE_FILTER) == 0) else {
        return Ok(Reply::Return(REFUSED));
    };
    let legacy = ctx.dll().instance(engine)?.generation != Generation::Current;
    if legacy && ctx.dll().instance(engine)?.engine.master().is_none() {
        return Err(unsupported(API, Xaudio2Case::SourceWithoutMaster));
    }
    let wave = match wave_at(ctx, wave)? {
        Ok(wave) => wave,
        Err(reply) => return Ok(reply),
    };
    let format: Format = match wave.verdict() {
        Verdict::Accepted(format) => format,
        Verdict::Refused if legacy => return Err(unsupported(API, Xaudio2Case::LegacyFormat)),
        Verdict::Refused => return Ok(Reply::Return(REFUSED)),
        Verdict::Compressed(Compression::Wma) => return Err(unsupported(API, Xaudio2Case::WmaSource)),
    };
    let sender = Sender { stage: None, channels: format.channels(), speakers: format.speakers(), fixed: (flags & NO_SRC != 0).then_some(format.rate()) };
    let sends = match sends_at(ctx, API, list, engine, sender)? {
        Ok(sends) => sends,
        Err(reply) => return Ok(reply),
    };
    let listener = (callback != 0).then_some(Listener(callback));
    let kind = Kind::Source(Box::new(Source::new(format, most, listener)));
    let voice = Voice::new(flags, format.channels(), format.rate(), sends, kind);
    let interface = if legacy { &super::legacy_vtables::IXAUDIO2SOURCEVOICE } else { &vtables::IXAUDIO2SOURCEVOICE };
    finish_voice(ctx, API, (engine, out, chain), interface, voice)
}

/// IXAudio2::CreateSubmixVoice。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, ProcessingStage, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_submix_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, (EngineRef(this), out, ChannelCount(channels), SampleRate(rate), VoiceFlags(flags), ProcessingStage(stage), list, chain): (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, ProcessingStage, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2::CreateSubmixVoice";
    let engine = owner(ctx, API, this)?;
    let asked = Channels::new(channels).zip(Rate::new(rate));
    let Some((channels, rate)) = asked.filter(|_| caller(ctx, engine) == Ok(Caller::Other) && out.get() != 0 && flags & !(USE_FILTER | SUBMIX_MORE) == 0) else {
        return Ok(Reply::Return(REFUSED));
    };
    if flags & SUBMIX_MORE != 0 {
        return Err(unsupported(API, Xaudio2Case::SubmixFlag));
    }
    let sends = match sends_at(ctx, API, list, engine, Sender { stage: Some(stage), channels, speakers: Speakers::Usual, fixed: None })? {
        Ok(sends) => sends,
        Err(reply) => return Ok(reply),
    };
    let rate = ctx.dll().instance(engine)?.engine.quantum().rate(rate);
    let voice = Voice::new(flags, channels, rate, sends, Kind::Submix { stage });
    let interface = match ctx.dll().instance(engine)?.generation {
        Generation::Current => &vtables::IXAUDIO2SUBMIXVOICE,
        Generation::Legacy { .. } => &super::legacy_vtables::IXAUDIO2SUBMIXVOICE,
    };
    finish_voice(ctx, API, (engine, out, chain), interface, voice)
}

/// 作る声を覚える。効果の列があれば、先に列を作る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, &str, (u32, Va, Va), &Interface, Voice) -> Result<Reply, End>)]
fn finish_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, api: &'static str, (engine, out, list): (u32, Va, Va), interface: &'static Interface, voice: Voice) -> Result<Reply, End> {
    if list.get() == 0 {
        return Ok(Reply::after(keep(ctx, engine, out, interface, voice)?, Reply::Return(S_OK)));
    }
    effects::supported(ctx, api, engine)?;
    let listed = match chain::listed(ctx, api, list, voice.channels().count())? {
        Ok(listed) => listed.ok_or(unsupported(api, Xaudio2Case::EffectAnswer))?,
        Err(reply) => return Ok(reply),
    };
    let made = ctx.com_object(interface)?;
    let after = After::Create { out: out.get(), voice: Box::new(voice) };
    chain::start(ctx, (engine, made), (Leaving::Replaced, Vec::new()), Some(listed), after)
}
