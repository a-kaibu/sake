//! どの種類の声にもある IXAudio2Voice の方法。

use super::args::{ChannelCount, OperationArg, VoiceRef};
use sake::end::End;
use sake::guest::{Va, host_len, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::leaf::then;
use sake::win::state;
use sake_xaudio2_core::engine::{Caller, Change};
use sake_xaudio2_core::levels::Matrix;
use sake_xaudio2_core::units::Channels;
use sake_xaudio2_core::voice::{Filter, Kind, Send, SendFiltering, Voice, VoiceId};

use super::cases::Xaudio2Case;
use super::chain::{self, After};
use sake_xaudio2_core::effects::Leaving;
use super::engine::{NO_SET, operation_set};
use super::making::{NO_SRC, sends_at};
use super::state::{Resting, Xaudio2, caller, time, voice, relax_clock};
use super::{Next, REFUSED, S_OK, output, service};
use sake_xaudio2_core::engine::Sender;
use sake_xaudio2_core::format::Speakers;

/// 音量の大きさの上限 (XAUDIO2_MAX_VOLUME_LEVEL、2^24)。
const LOUDEST: f32 = 16_777_216.0;

/// 声の変更を頼む (組があれば CommitChanges まで溜める)。止めたエンジンの掃き出しは、知らせを呼んで続ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, u32, u32, Change) -> Result<Reply, End>)]
pub(super) fn change(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, this: u32, set: u32, change: Change) -> Result<Reply, End> {
    let (from, now) = (caller(ctx, engine)?, time(ctx));
    let tell = ctx.dll_mut().instance_mut(engine)?.engine.change(VoiceId(this), operation_set(set), change, from, now);
    service::poke(ctx, engine)?;
    match tell {
        Some(tell) => service::call(ctx, tell, then::<Xaudio2>(&Next::Flushing { voice: this })),
        None => Ok(Reply::Return(S_OK)),
    }
}

/// `bytes` を `out` へ書いて戻る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va, &[u8]) -> Result<Reply, End>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Xaudio2>, out: Va, bytes: &[u8]) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, bytes)?, Reply::Return(S_OK)))
}

/// 番地からの `count` 個の単精度の数。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va, usize) -> Result<Result<Vec<f32>, Reply>, End>)]
fn numbers_at(ctx: &mut Ctx<'_, '_, Xaudio2>, at: Va, count: usize) -> Result<Result<Vec<f32>, Reply>, End> {
    let process = ctx.process();
    let read = sake::win::abi::read_vec(process, ctx.env(), at, count.saturating_mul(4));
    let place = ctx.at();
    Ok(sake::win::abi::Guest::or_raise(read, place)?.map(|bytes| bytes.as_chunks::<4>().0.iter().map(|word| f32::from_le_bytes(*word)).collect()))
}

/// 単精度の数を並べたバイト。
fn number_bytes(numbers: &[f32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// 番地の XAUDIO2_FILTER_PARAMETERS。受けないフィルタは `None`。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, Va) -> Result<Result<Option<Filter>, Reply>, End>)]
fn filter_at(ctx: &mut Ctx<'_, '_, Xaudio2>, at: Va) -> Result<Result<Option<Filter>, Reply>, End> {
    Ok(ctx.read_or_raise::<[u32; 3]>(at)?.map(|[kind, frequency, damping]| Filter::new(kind, f32::from_bits(frequency), f32::from_bits(damping))))
}

/// 声の、`to` への送り。`to` が 0 なら、一つだけの送り。
fn send_to(voice: &Voice, to: u32) -> Option<&Send> {
    match (to, voice.sends()) {
        (0, [only]) => Some(only),
        (0, _) => None,
        (_, sends) => sends.iter().find(|send| send.to().0 == to),
    }
}

/// 主の声か。
const fn master(voice: &Voice) -> bool {
    matches!(voice.kind(), Kind::Master)
}

/// IXAudio2Voice::GetVoiceDetails — 作った旗、今の旗 (同じ)、チャンネルの数、周波数。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_voice_details(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Reply, End> {
    let (_, found) = voice(ctx, "IXAudio2Voice::GetVoiceDetails", this)?;
    let words = [found.flags(), found.flags(), u32::from(found.channels().count()), found.rate().hertz()];
    if out.get() == 0 { Ok(Reply::Return(S_OK)) } else { put(ctx, out, &le_bytes(&words)) }
}

/// IXAudio2Voice::SetOutputVoices — 行列とフィルタは、同じ送り先でも初めに戻る。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn set_output_voices(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), list): (VoiceRef, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2Voice::SetOutputVoices";
    let (engine, found) = voice(ctx, API, this)?;
    let (stage, speakers) = match found.kind() {
        Kind::Source(source) => (None, source.format().speakers()),
        Kind::Submix { stage } => (Some(*stage), Speakers::Usual),
        Kind::Master => return Ok(Reply::Return(REFUSED)),
    };
    let fixed = (found.source().is_some() && found.flags() & NO_SRC != 0).then_some(found.rate());
    let sender = Sender { stage, channels: found.channels(), speakers, fixed };
    if caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(REFUSED));
    }
    match sends_at(ctx, API, list, engine, sender)? {
        Ok(sends) => {
            let now = time(ctx);
            ctx.dll_mut().instance_mut(engine)?.engine.set_sends(VoiceId(this), sends, now);
            Ok(Reply::Return(S_OK))
        }
        Err(reply) => Ok(reply),
    }
}

/// IXAudio2Voice::SetFilterParameters。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va, OperationArg)) -> Result<Reply, End>)]
pub(super) fn set_filter_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), parameters, OperationArg(set)): (VoiceRef, Va, OperationArg)) -> Result<Reply, End> {
    let (engine, found) = voice(ctx, "IXAudio2Voice::SetFilterParameters", this)?;
    if set == NO_SET || parameters.get() == 0 || master(found) || found.flags() & super::making::USE_FILTER == 0 {
        return Ok(Reply::Return(REFUSED));
    }
    match filter_at(ctx, parameters)? {
        Ok(Some(filter)) => change(ctx, engine, this, set, Change::Filter(filter)),
        Ok(None) => Ok(Reply::Return(REFUSED)),
        Err(reply) => Ok(reply),
    }
}

/// IXAudio2Voice::GetFilterParameters。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_filter_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Reply, End> {
    let (_, found) = voice(ctx, "IXAudio2Voice::GetFilterParameters", this)?;
    let filter = found.filter().words();
    if out.get() == 0 || master(found) { Ok(Reply::Return(S_OK)) } else { put(ctx, out, &le_bytes(&filter)) }
}

/// IXAudio2Voice::SetOutputFilterParameters。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, VoiceRef, Va, OperationArg)) -> Result<Reply, End>)]
pub(super) fn set_output_filter_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), VoiceRef(to), parameters, OperationArg(set)): (VoiceRef, VoiceRef, Va, OperationArg)) -> Result<Reply, End> {
    let (engine, found) = voice(ctx, "IXAudio2Voice::SetOutputFilterParameters", this)?;
    let target = send_to(found, to).filter(|send| send.filtering() == SendFiltering::With).map(Send::to);
    let Some(target) = target.filter(|_| set != NO_SET && parameters.get() != 0) else { return Ok(Reply::Return(REFUSED)) };
    match filter_at(ctx, parameters)? {
        Ok(Some(filter)) => change(ctx, engine, this, set, Change::SendFilter { to: target, filter }),
        Ok(None) => Ok(Reply::Return(REFUSED)),
        Err(reply) => Ok(reply),
    }
}

/// IXAudio2Voice::GetOutputFilterParameters。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_output_filter_parameters(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), VoiceRef(to), out): (VoiceRef, VoiceRef, Va)) -> Result<Reply, End> {
    let (_, found) = voice(ctx, "IXAudio2Voice::GetOutputFilterParameters", this)?;
    match send_to(found, to).map(|send| send.filter().words()) {
        Some(filter) if out.get() != 0 => put(ctx, out, &le_bytes(&filter)),
        Some(_) | None => Ok(Reply::Return(S_OK)),
    }
}

/// IXAudio2Voice::SetVolume — 負なら逆相。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, f32, OperationArg)) -> Result<Reply, End>)]
pub(super) fn set_volume(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), volume, OperationArg(set)): (VoiceRef, f32, OperationArg)) -> Result<Reply, End> {
    let (engine, _) = voice(ctx, "IXAudio2Voice::SetVolume", this)?;
    if set == NO_SET || !(-LOUDEST..=LOUDEST).contains(&volume) {
        return Ok(Reply::Return(REFUSED));
    }
    let (from, now) = (caller(ctx, engine)?, time(ctx));
    ctx.dll_mut().instance_mut(engine)?.engine.set_volume(VoiceId(this), volume, operation_set(set), from, now);
    service::poke(ctx, engine)?;
    Ok(Reply::Return(S_OK))
}

/// IXAudio2Voice::GetVolume — 頼んだ音量 (溜めた変更でもすぐ)。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_volume(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Reply, End> {
    let volume = voice(ctx, "IXAudio2Voice::GetVolume", this)?.1.volume();
    if out.get() == 0 { Ok(Reply::Return(S_OK)) } else { put(ctx, out, &volume.to_le_bytes()) }
}

/// IXAudio2Voice::SetChannelVolumes。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, ChannelCount, Va, OperationArg)) -> Result<Reply, End>)]
pub(super) fn set_channel_volumes(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), ChannelCount(channels), levels, OperationArg(set)): (VoiceRef, ChannelCount, Va, OperationArg)) -> Result<Reply, End> {
    let (engine, found) = voice(ctx, "IXAudio2Voice::SetChannelVolumes", this)?;
    if set == NO_SET || levels.get() == 0 || master(found) || channels != u32::from(found.channels().count()) {
        return Ok(Reply::Return(REFUSED));
    }
    let count = found.levels().len();
    match numbers_at(ctx, levels, count)? {
        Ok(levels) => {
            let (from, now) = (caller(ctx, engine)?, time(ctx));
            ctx.dll_mut().instance_mut(engine)?.engine.set_levels(VoiceId(this), levels, operation_set(set), from, now);
            service::poke(ctx, engine)?;
            Ok(Reply::Return(S_OK))
        }
        Err(reply) => Ok(reply),
    }
}

/// IXAudio2Voice::GetChannelVolumes。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, ChannelCount, Va)) -> Result<Reply, End>)]
pub(super) fn get_channel_volumes(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), ChannelCount(channels), out): (VoiceRef, ChannelCount, Va)) -> Result<Reply, End> {
    let (_, found) = voice(ctx, "IXAudio2Voice::GetChannelVolumes", this)?;
    if out.get() == 0 || master(found) || channels != u32::from(found.channels().count()) {
        return Ok(Reply::Return(S_OK));
    }
    let bytes = number_bytes(found.levels());
    put(ctx, out, &bytes)
}

/// 行列の形 `(from, into)` が、声と送り先のチャンネルの数か。
fn fits(ctx: &Ctx<'_, '_, Xaudio2>, engine: u32, found: &Voice, send: &Send, (from, into): (u32, u32)) -> Result<bool, End> {
    let target = ctx.dll().instance(engine)?.engine.voice(send.to());
    Ok(target.is_some_and(|target| u32::from(found.channels().count()) == from && u32::from(target.channels().count()) == into))
}

/// IXAudio2Voice::SetOutputMatrix。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, VoiceRef, ChannelCount, ChannelCount, Va, OperationArg)) -> Result<Reply, End>)]
pub(super) fn set_output_matrix(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), VoiceRef(to), ChannelCount(from), ChannelCount(into), levels, OperationArg(set)): (VoiceRef, VoiceRef, ChannelCount, ChannelCount, Va, OperationArg)) -> Result<Reply, End> {
    let (engine, found) = voice(ctx, "IXAudio2Voice::SetOutputMatrix", this)?;
    let Some(send) = send_to(found, to).filter(|_| set != NO_SET && levels.get() != 0) else { return Ok(Reply::Return(REFUSED)) };
    let target = send.to();
    if !fits(ctx, engine, found, send, (from, into))? {
        return Ok(Reply::Return(REFUSED));
    }
    let shape = Channels::new(from).zip(Channels::new(into)).ok_or(state("XAudio2 の行列の形が範囲の外"))?;
    match numbers_at(ctx, levels, host_len(from.saturating_mul(into)))? {
        Ok(levels) => {
            let matrix = Matrix::new(shape.0, shape.1, levels).ok_or(state("XAudio2 の行列の数が合わない"))?;
            let (caller, now) = (caller(ctx, engine)?, time(ctx));
            ctx.dll_mut().instance_mut(engine)?.engine.set_matrix(VoiceId(this), target, matrix, operation_set(set), caller, now);
            service::poke(ctx, engine)?;
            Ok(Reply::Return(S_OK))
        }
        Err(reply) => Ok(reply),
    }
}

/// IXAudio2Voice::GetOutputMatrix。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, VoiceRef, ChannelCount, ChannelCount, Va)) -> Result<Reply, End>)]
pub(super) fn get_output_matrix(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), VoiceRef(to), ChannelCount(from), ChannelCount(into), out): (VoiceRef, VoiceRef, ChannelCount, ChannelCount, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2Voice::GetOutputMatrix";
    let (engine, found) = voice(ctx, API, this)?;
    let Some(send) = send_to(found, to).filter(|_| out.get() != 0) else { return Ok(Reply::Return(S_OK)) };
    if !fits(ctx, engine, found, send, (from, into))? {
        return Ok(Reply::Return(S_OK));
    }
    let bytes = number_bytes(send.matrix().ok_or(unsupported(API, Xaudio2Case::DefaultMatrix))?.gains());
    put(ctx, out, &bytes)
}

/// IXAudio2Voice::DestroyVoice — 知らせの中か、この声へ送る声が残っていれば何もしない。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef,)) -> Result<Reply, End>)]
pub(super) fn destroy_voice(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this),): (VoiceRef,)) -> Result<Reply, End> {
    let (engine, _) = voice(ctx, "IXAudio2Voice::DestroyVoice", this)?;
    if super::engine::feeds(ctx, engine, this)? || caller(ctx, engine)? == Caller::Sound {
        return Ok(Reply::Return(S_OK));
    }
    destroy(ctx, engine, this)
}

/// 拍の終わりを待ってから、知らせを出さずに声を片付ける。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, u32, u32) -> Result<Reply, End>)]
pub(super) fn destroy(ctx: &mut Ctx<'_, '_, Xaudio2>, engine: u32, this: u32) -> Result<Reply, End> {
    if let Some(reply) = service::wait_rest(ctx, engine, Resting::Destroy { engine, voice: this })? {
        return Ok(reply);
    }
    let effects = chain::opened(ctx, engine, this)?;
    if !effects.is_empty() {
        let main = ctx.dll().instance(engine)?.engine.master() == Some(VoiceId(this));
        let leaving = if main { Leaving::MasterDestroyed } else { Leaving::Replaced };
        return chain::start(ctx, "IXAudio2Voice::DestroyVoice", (engine, this), (leaving, effects), None, After::Destroy);
    }
    let instance = ctx.dll_mut().instance_mut(engine)?;
    let gone = instance.engine.remove(VoiceId(this)).ok_or(state("XAudio2 の声が無い"))?;
    if let Some(mut heard) = instance.heard.remove(&this) {
        output::close(&mut heard, ctx.env(), sake::host::SoundStream(this));
    }
    ctx.dll_mut().voices.remove(&this);
    ctx.free_com_object(this)?;
    if matches!(gone.kind(), Kind::Master) {
        relax_clock(ctx)?;
    }
    Ok(Reply::Return(S_OK))
}

/// IXAudio2MasteringVoice::GetChannelMask — チャンネルの数の既定の話者の配置。
#[flux_rs::spec(fn(&mut Ctx<Xaudio2>, (VoiceRef, Va)) -> Result<Reply, End>)]
pub(super) fn get_channel_mask(ctx: &mut Ctx<'_, '_, Xaudio2>, (VoiceRef(this), out): (VoiceRef, Va)) -> Result<Reply, End> {
    const API: &str = "IXAudio2MasteringVoice::GetChannelMask";
    let channels = voice(ctx, API, this)?.1.channels();
    let mask = sake_xaudio2_core::format::mask_of(channels).ok_or(unsupported(API, Xaudio2Case::DefaultMatrix))?;
    put(ctx, out, &mask.to_le_bytes())
}
