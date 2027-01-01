//! 声を作る方法 (CreateSourceVoice、CreateSubmixVoice、CreateMasteringVoice) の、引数の確かめとゲストのメモリの読み取り。区画と
//! 効果の列は呼ぶ側が作る。

use sake_vector::real::Real;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::args::{ChannelCount, DeviceIndex, EngineRef, ProcessingStage, SampleRate, StreamCategory, VoiceCallbackRef, VoiceFlags};
use crate::control::engine::owner;
use crate::control::routing::sends_at;
use crate::control::{Controlling, REFUSED, caller};
use crate::engine::{Caller, Sender};
use crate::format::{Compression, Speakers, Verdict};
use crate::state::{Generation, Instance};
use crate::units::{Channels, Rate, Ratio};
use crate::voice::{Kind, Listener, NO_PITCH, NO_SRC, Source, USE_FILTER, Voice};

mod wave;
#[cfg(test)]
mod tests;

/// 混ぜる声の、説明の無い旗。
const SUBMIX_MORE: u32 = 0x400;
/// 主の声の、音の種類 (AUDIO_STREAM_CATEGORY) の数。
const CATEGORIES: u32 = 12;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 2.9 の主の声の GetVoiceDetails の旗。
const MASTER_FLAGS: u32 = 0x2_0000;
/// 主の声の、0 で頼んだ時のチャンネルの数と周波数 (仮想の終端の混ぜる形式)。
const DEFAULT_OUT: (u32, u32) = (2, 48_000);

sake_core::cases! {
    /// 声を作る方法の、扱わない使い方。
    MakingCase {
        NamedDevice = "Windows で測っていない、番号の文字列で選ぶ出力の終端",
        SubmixFlag = "混ぜる声の、説明の無い旗 0x400",
        WmaSource = "WMA の形式のソース声",
        SourceWithoutMaster = "主の声の無い 2.7 のエンジンのソース声 (実機は落ちる)",
        SecondMaster = "2.7 のエンジンの二つ目の主の声 (実機は受ける)",
        LegacyMasterFlags = "2.7 の主の声の 0 でない旗 (実機は受ける)",
        LegacyFormat = "2.9 が断る形式の 2.7 のソース声 (nBlockAlign が合わなくても実機は受ける)",
    }
}

/// 作ると決めた声。
#[derive(Debug)]
pub struct Planned {
    /// エンジン。
    pub engine: u32,
    /// 声の番地の出力先。
    pub out: Va,
    /// 効果の列の記述 (0 は効果なし)。
    pub chain: Va,
    /// 作る声。
    pub voice: Box<Voice>,
}

/// 確かめた後に行うこと。
#[derive(Debug)]
pub enum Plan {
    /// この語を返して、何も作らない。
    Answer(u32),
    /// 声を作る。
    Make(Planned),
}

/// CreateSourceVoice の引数。
pub type SourceArgs = (EngineRef, Va, Va, VoiceFlags, Real, VoiceCallbackRef, Va, Va);
/// CreateSubmixVoice の引数。
pub type SubmixArgs = (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, ProcessingStage, Va, Va);
/// CreateMasteringVoice (2.9) の引数。
pub type MasteringArgs = (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, Va, Va, StreamCategory);
/// CreateMasteringVoice (2.7) の引数。
pub type LegacyMasteringArgs = (EngineRef, Va, ChannelCount, SampleRate, VoiceFlags, DeviceIndex, Va);

/// エンジン `this` を持つ IXAudio2 の番地。
fn engine_of(calls: &Controlling<'_>, this: u32) -> Result<u32, Halt> {
    owner(calls.engines, calls.unknowns, this).map_err(|case| Halt::Refused(case.into()))
}

/// エンジン `engine`。
fn held<'a>(calls: &'a Controlling<'_>, engine: u32) -> Result<&'a Instance, Halt> {
    calls.engines.get(&engine).ok_or(Halt::Broken(sake_core::end::Broken::State("XAudio2 のエンジンが無い")))
}

/// IXAudio2::CreateSourceVoice。知らせの中と、受けない引数は XAUDIO2_E_INVALID_CALL。
///
/// # 契約
/// - 後: 作らない答えは出力先を残す @test(prop_source_voices_are_planned)
///
/// # Errors
///
/// 読めない番地は [`Halt::Fault`]、扱わない使い方は [`Halt::Refused`]。
pub fn source(mut calls: Controlling<'_>, (EngineRef(this), out, wave, VoiceFlags(flags), most, VoiceCallbackRef(callback), list, chain): SourceArgs) -> Result<Plan, Halt> {
    let engine = engine_of(&calls, this)?;
    let outside = caller(&mut calls, engine)? == Caller::Other;
    // 比の上限は 1/1024 から 1024 (XAUDIO2_MIN_FREQ_RATIO、XAUDIO2_MAX_FREQ_RATIO)。
    let Some(most) = Ratio::new(f32::from_bits(most.bits())).filter(|_| outside && out.get() != 0 && wave.get() != 0 && flags & !(NO_PITCH | NO_SRC | USE_FILTER) == 0) else {
        return Ok(Plan::Answer(REFUSED));
    };
    let legacy = held(&calls, engine)?.generation != Generation::Current;
    if legacy && held(&calls, engine)?.engine.master().is_none() {
        return Err(Halt::Refused(MakingCase::SourceWithoutMaster.into()));
    }
    let format = match wave::read(&mut calls.guest, wave)?.verdict() {
        Verdict::Accepted(format) => format,
        Verdict::Refused if legacy => return Err(Halt::Refused(MakingCase::LegacyFormat.into())),
        Verdict::Refused => return Ok(Plan::Answer(REFUSED)),
        Verdict::Compressed(Compression::Wma) => return Err(Halt::Refused(MakingCase::WmaSource.into())),
    };
    let sender = Sender { stage: None, channels: format.channels(), speakers: format.speakers(), fixed: (flags & NO_SRC != 0).then_some(format.rate()) };
    let Some(instance) = calls.engines.get(&engine) else { return Ok(Plan::Answer(REFUSED)) };
    let Some(sends) = sends_at(&mut calls.guest, &instance.engine, list, sender)? else { return Ok(Plan::Answer(REFUSED)) };
    let listener = (callback != 0).then_some(Listener(callback));
    let kind = Kind::Source(Box::new(Source::new(format, most, listener)));
    let voice = Box::new(Voice::new(flags, format.channels(), format.rate(), sends, kind));
    Ok(Plan::Make(Planned { engine, out, chain, voice }))
}

/// IXAudio2::CreateSubmixVoice。
///
/// # 契約
/// - 後: 作らない答えは出力先を残す @test(prop_mixing_voices_are_planned)
///
/// # Errors
///
/// 読めない番地は [`Halt::Fault`]、扱わない使い方は [`Halt::Refused`]。
pub fn submix(mut calls: Controlling<'_>, (EngineRef(this), out, ChannelCount(channels), SampleRate(rate), VoiceFlags(flags), ProcessingStage(stage), list, chain): SubmixArgs) -> Result<Plan, Halt> {
    let engine = engine_of(&calls, this)?;
    let outside = caller(&mut calls, engine)? == Caller::Other;
    let asked = Channels::new(channels).zip(Rate::new(rate));
    let Some((channels, rate)) = asked.filter(|_| outside && out.get() != 0 && flags & !(USE_FILTER | SUBMIX_MORE) == 0) else {
        return Ok(Plan::Answer(REFUSED));
    };
    if flags & SUBMIX_MORE != 0 {
        return Err(Halt::Refused(MakingCase::SubmixFlag.into()));
    }
    let Some(instance) = calls.engines.get(&engine) else { return Ok(Plan::Answer(REFUSED)) };
    let sender = Sender { stage: Some(stage), channels, speakers: Speakers::Usual, fixed: None };
    let Some(sends) = sends_at(&mut calls.guest, &instance.engine, list, sender)? else { return Ok(Plan::Answer(REFUSED)) };
    let rate = held(&calls, engine)?.engine.quantum().rate(rate);
    let voice = Box::new(Voice::new(flags, channels, rate, sends, Kind::Submix { stage }));
    Ok(Plan::Make(Planned { engine, out, chain, voice }))
}

/// IXAudio2::CreateMasteringVoice。
///
/// # 契約
/// - 後: 主の声があれば作らない @test(prop_mixing_voices_are_planned)
///
/// # Errors
///
/// 読めない番地は [`Halt::Fault`]、扱わない使い方は [`Halt::Refused`]。
pub fn mastering(mut calls: Controlling<'_>, (EngineRef(this), out, ChannelCount(channels), SampleRate(rate), VoiceFlags(flags), device, chain, StreamCategory(category)): MasteringArgs) -> Result<Plan, Halt> {
    let engine = engine_of(&calls, this)?;
    let outside = caller(&mut calls, engine)? == Caller::Other;
    let taken = held(&calls, engine)?.engine.master().is_some();
    let Some(wanted) = asked(ChannelCount(channels), SampleRate(rate)).filter(|_| outside && !taken && out.get() != 0 && flags == 0) else {
        return Ok(Plan::Answer(REFUSED));
    };
    if category >= CATEGORIES {
        return Ok(Plan::Answer(E_INVALIDARG));
    }
    if device.get() != 0 {
        // 終端の番号は波括弧で始まる。他の文字列は、どの終端も指さない。
        return if calls.guest.read::<2>(device)? == [b'{', 0] { Err(Halt::Refused(MakingCase::NamedDevice.into())) } else { Ok(Plan::Answer(E_INVALIDARG)) };
    }
    let voice = Box::new(master(held(&calls, engine)?, wanted));
    Ok(Plan::Make(Planned { engine, out, chain, voice }))
}

/// IXAudio2::CreateMasteringVoice (2.7)。出力先は文字列でなく装置の番号で、装置は一つ。
///
/// # 契約
/// - 後: 二つ目の主の声と 0 でない旗は扱わない @test(prop_mixing_voices_are_planned)
///
/// # Errors
///
/// 扱わない使い方は [`Halt::Refused`]。
pub fn mastering_legacy(mut calls: Controlling<'_>, (EngineRef(this), out, ChannelCount(channels), SampleRate(rate), VoiceFlags(flags), DeviceIndex(index), chain): LegacyMasteringArgs) -> Result<Plan, Halt> {
    let engine = engine_of(&calls, this)?;
    if flags != 0 {
        return Err(Halt::Refused(MakingCase::LegacyMasterFlags.into()));
    }
    if held(&calls, engine)?.engine.master().is_some() {
        return Err(Halt::Refused(MakingCase::SecondMaster.into()));
    }
    let outside = caller(&mut calls, engine)? == Caller::Other;
    let Some(wanted) = asked(ChannelCount(channels), SampleRate(rate)).filter(|_| outside && out.get() != 0 && index == 0) else {
        return Ok(Plan::Answer(REFUSED));
    };
    let voice = Box::new(master(held(&calls, engine)?, wanted));
    Ok(Plan::Make(Planned { engine, out, chain, voice }))
}

/// 頼まれたチャンネルの数と周波数 (0 は仮想の終端の形式)。受けなければ `None`。
fn asked(ChannelCount(channels): ChannelCount, SampleRate(rate): SampleRate) -> Option<(Channels, Rate)> {
    let channels = Channels::new(if channels == 0 { DEFAULT_OUT.0 } else { channels });
    let rate = Rate::new(if rate == 0 { DEFAULT_OUT.1 } else { rate });
    channels.zip(rate)
}

/// 受けた形式の主の声。
fn master(instance: &Instance, (channels, rate): (Channels, Rate)) -> Voice {
    let rate = instance.engine.quantum().rate(rate);
    let flags = match instance.generation {
        Generation::Current => MASTER_FLAGS,
        Generation::Legacy { .. } => 0,
    };
    Voice::new(flags, channels, rate, Vec::new(), Kind::Master)
}
