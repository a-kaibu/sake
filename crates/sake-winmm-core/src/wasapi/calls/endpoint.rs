//! 出力の終端の音量 (IAudioEndpointVolume・IAudioEndpointVolumeEx) の方法 (Windows 実機 guest/wasapivolume.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, Index, SingleBits, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::enumeration::done;
use super::listeners::announced;
use super::services::answered;
use super::pending::{Pending, operation, resumed};
use super::{AudioCase, E_INVALIDARG, E_POINTER, Endpoints, S_OK, Wanting, put, thing};
use crate::wasapi::endpoint::{self, CHANNELS, INCREMENT, LOWEST, STEPS, Volume};
use crate::wasapi::objects::Thing;

/// S_FALSE (変わらない消音)。
const S_FALSE: u32 = 1;

/// 一度だけ最後のエラーを 0 にする所。
#[derive(Clone, Copy, Debug)]
pub(super) enum Once {
    /// 範囲の外の値を断る E_INVALIDARG (音量を置く方法と GetVolumeRangeChannel で分け合う)。
    Refusal,
    /// RegisterControlChangeNotify。
    Listen,
}

/// 範囲の外の値を断る E_INVALIDARG。プロセスで初めの一回は最後のエラーを 0 にする。
const fn refusal(state: &mut Endpoints<'_>) -> Step<Wanting, Pending> {
    let clears = first(state, Once::Refusal);
    answered(E_INVALIDARG, clears)
}

/// 初めての `once` なら真。
pub(super) const fn first(state: &mut Endpoints<'_>, once: Once) -> bool {
    let bit = match once {
        Once::Refusal => 1,
        Once::Listen => 4,
    };
    let fresh = state.audio.speaker.cleared & bit == 0;
    state.audio.speaker.cleared |= bit;
    fresh
}

/// `this` が終端の音量かを確かめて、今の音量。
pub(super) fn volume(state: &Endpoints<'_>, this: u32) -> Result<Volume, Halt> {
    match thing(state.audio, this)? {
        (_, Thing::Volume) => Ok(state.audio.speaker.volume),
        _ => Err(Halt::Refused(AudioCase::NotObject.into())),
    }
}

/// 出力先の列 `outs` がどれも NULL でなければ、順に `words` を書いて S_OK。NULL があれば何も書かず E_POINTER。
fn tell<const N: usize>(mut state: Endpoints<'_>, outs: [Va; N], words: [u32; N]) -> Result<Step<Wanting, Pending>, Halt> {
    if outs.iter().any(|out| out.get() == 0) {
        return Ok(done(E_POINTER));
    }
    for (out, word) in outs.into_iter().zip(words) {
        put(&mut state.guest, out, &word.to_le_bytes())?;
    }
    Ok(done(S_OK))
}

operation!(
    /// IAudioEndpointVolume::GetChannelCount。
    GetChannelCount, (ComObject, Va), get_channel_count
);
operation!(
    /// IAudioEndpointVolume::SetMasterVolumeLevel。
    SetMasterVolumeLevel, (ComObject, SingleBits, Va), set_master_level
);
operation!(
    /// IAudioEndpointVolume::SetMasterVolumeLevelScalar。
    SetMasterVolumeLevelScalar, (ComObject, SingleBits, Va), set_master_scalar
);
operation!(
    /// IAudioEndpointVolume::GetMasterVolumeLevel。
    GetMasterVolumeLevel, (ComObject, Va), get_master_level
);
operation!(
    /// IAudioEndpointVolume::GetMasterVolumeLevelScalar。
    GetMasterVolumeLevelScalar, (ComObject, Va), get_master_scalar
);
operation!(
    /// IAudioEndpointVolume::SetChannelVolumeLevel。
    SetChannelVolumeLevel, (ComObject, Index, SingleBits, Va), set_channel_level
);
operation!(
    /// IAudioEndpointVolume::SetChannelVolumeLevelScalar。
    SetChannelVolumeLevelScalar, (ComObject, Index, SingleBits, Va), set_channel_scalar
);
operation!(
    /// IAudioEndpointVolume::GetChannelVolumeLevel。
    GetChannelVolumeLevel, (ComObject, Index, Va), get_channel_level
);
operation!(
    /// IAudioEndpointVolume::GetChannelVolumeLevelScalar。
    GetChannelVolumeLevelScalar, (ComObject, Index, Va), get_channel_scalar
);
operation!(
    /// IAudioEndpointVolume::SetMute。
    SetMute, (ComObject, ValueType, Va), set_mute
);
operation!(
    /// IAudioEndpointVolume::GetMute。
    GetMute, (ComObject, Va), get_mute
);
operation!(
    /// IAudioEndpointVolume::GetVolumeStepInfo。
    GetVolumeStepInfo, (ComObject, Va, Va), get_step_info
);
operation!(
    /// IAudioEndpointVolume::VolumeStepUp。
    VolumeStepUp, (ComObject, Va), step_up
);
operation!(
    /// IAudioEndpointVolume::VolumeStepDown。
    VolumeStepDown, (ComObject, Va), step_down
);
operation!(
    /// IAudioEndpointVolume::QueryHardwareSupport。
    QueryHardwareSupport, (ComObject, Va), query_hardware
);
operation!(
    /// IAudioEndpointVolume::GetVolumeRange。
    GetVolumeRange, (ComObject, Va, Va, Va), get_range
);
operation!(
    /// IAudioEndpointVolumeEx::GetVolumeRangeChannel。
    GetVolumeRangeChannel, (ComObject, Index, Va, Va, Va), get_channel_range
);

/// 全チャンネルの数。
fn get_channel_count(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    volume(&state, this.0)?;
    tell(state, [out], [u32::from(CHANNELS)])
}

/// 全体を `decibels` にして、変わっていれば知らせる。
fn change_master(state: Endpoints<'_>, before: Volume, decibels: f32, context: Va) -> Result<Step<Wanting, Pending>, Halt> {
    let mut after = before;
    after.set_master(decibels);
    if after == before {
        return Ok(done(S_OK));
    }
    announced(state, after, context, S_OK)
}

/// デシベルの引数。範囲の外は `None`。
fn given(level: SingleBits) -> Option<f32> {
    let decibels = f32::from_bits(level.0);
    endpoint::taken(decibels, LOWEST, 0.0).then_some(decibels)
}

/// 段の値の引数のデシベル。範囲の外は `None`。
fn given_scalar(level: SingleBits) -> Option<f32> {
    let scalar = f32::from_bits(level.0);
    endpoint::taken(scalar, 0.0, 1.0).then(|| endpoint::decibels_of_taken(scalar))
}

fn set_master_level(mut state: Endpoints<'_>, (this, level, context): (ComObject, SingleBits, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let before = volume(&state, this.0)?;
    let Some(decibels) = given(level) else { return Ok(refusal(&mut state)) };
    change_master(state, before, decibels, context)
}

fn set_master_scalar(mut state: Endpoints<'_>, (this, level, context): (ComObject, SingleBits, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let before = volume(&state, this.0)?;
    let Some(decibels) = given_scalar(level) else { return Ok(refusal(&mut state)) };
    change_master(state, before, decibels, context)
}

fn get_master_level(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let master = volume(&state, this.0)?.master();
    tell(state, [out], [master.to_bits()])
}

fn get_master_scalar(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let master = volume(&state, this.0)?.master();
    tell(state, [out], [endpoint::scalar_of(master).to_bits()])
}

/// チャンネル `channel` を `decibels` にして知らせる (同じ値でも知らせる)。
fn change_channel(state: Endpoints<'_>, before: Volume, (channel, decibels): (u32, f32), context: Va) -> Result<Step<Wanting, Pending>, Halt> {
    let mut after = before;
    if !after.set_channel(channel, decibels) {
        return Ok(done(E_INVALIDARG));
    }
    announced(state, after, context, S_OK)
}

fn set_channel_level(mut state: Endpoints<'_>, (this, channel, level, context): (ComObject, Index, SingleBits, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let before = volume(&state, this.0)?;
    let Some(decibels) = given(level) else { return Ok(refusal(&mut state)) };
    change_channel(state, before, (channel.0, decibels), context)
}

fn set_channel_scalar(mut state: Endpoints<'_>, (this, channel, level, context): (ComObject, Index, SingleBits, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let before = volume(&state, this.0)?;
    let Some(decibels) = given_scalar(level) else { return Ok(refusal(&mut state)) };
    change_channel(state, before, (channel.0, decibels), context)
}

/// チャンネル `channel` の値を `out` へ。無いチャンネルは 0 を書いて E_INVALIDARG。
fn tell_channel(mut state: Endpoints<'_>, channel: Option<u32>, out: Va) -> Result<Step<Wanting, Pending>, Halt> {
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    put(&mut state.guest, out, &channel.absent(Absent::NotFound, 0).to_le_bytes())?;
    Ok(done(if channel.is_some() { S_OK } else { E_INVALIDARG }))
}

fn get_channel_level(state: Endpoints<'_>, (this, channel, out): (ComObject, Index, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let level = volume(&state, this.0)?.channel(channel.0).map(f32::to_bits);
    tell_channel(state, level, out)
}

fn get_channel_scalar(state: Endpoints<'_>, (this, channel, out): (ComObject, Index, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let level = volume(&state, this.0)?.channel(channel.0).map(|decibels| endpoint::scalar_of(decibels).to_bits());
    tell_channel(state, level, out)
}

fn set_mute(state: Endpoints<'_>, (this, muted, context): (ComObject, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let mut after = volume(&state, this.0)?;
    if !after.set_muted(muted.0) {
        return Ok(done(S_FALSE));
    }
    announced(state, after, context, S_OK)
}

fn get_mute(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let muted = volume(&state, this.0)?.muted();
    tell(state, [out], [muted])
}

fn get_step_info(state: Endpoints<'_>, (this, step, count): (ComObject, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let current = endpoint::step_of(volume(&state, this.0)?.master());
    tell(state, [step, count], [u32::from(current), u32::from(STEPS)])
}

/// 段を一つ動かす (`up` なら上へ)。端では変わらない。
fn stepped(state: Endpoints<'_>, this: ComObject, context: Va, up: bool) -> Result<Step<Wanting, Pending>, Halt> {
    let before = volume(&state, this.0)?;
    let current = endpoint::step_of(before.master());
    let next = if up { current.saturating_add(1) } else { current.saturating_sub(1) };
    change_master(state, before, endpoint::decibels_of_step(next), context)
}

fn step_up(state: Endpoints<'_>, (this, context): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    stepped(state, this, context, true)
}

fn step_down(state: Endpoints<'_>, (this, context): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    stepped(state, this, context, false)
}

fn query_hardware(state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    volume(&state, this.0)?;
    tell(state, [out], [0])
}

/// 下限・上限・刻み。
const fn range() -> [u32; 3] {
    [LOWEST.to_bits(), 0.0_f32.to_bits(), INCREMENT.to_bits()]
}

fn get_range(state: Endpoints<'_>, (this, low, high, step): (ComObject, Va, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    volume(&state, this.0)?;
    tell(state, [low, high, step], range())
}

fn get_channel_range(mut state: Endpoints<'_>, (this, channel, low, high, step): (ComObject, Index, Va, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    volume(&state, this.0)?;
    if channel.0 >= u32::from(CHANNELS) {
        return Ok(refusal(&mut state));
    }
    tell(state, [low, high, step], range())
}

/// 中身の読み出し (知らせの文脈の GUID)。NULL は 0 の GUID。
pub(super) fn context_of(state: &mut Endpoints<'_>, context: Va) -> Result<[u8; 16], Halt> {
    if context.get() == 0 {
        return Ok([0; 16]);
    }
    refuse_fault(state.guest.read::<16>(context), AudioCase::UnreadableArgument)
}

