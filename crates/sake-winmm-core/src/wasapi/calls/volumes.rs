//! セッションの音量 (ISimpleAudioVolume) と流れの音量 (IAudioStreamVolume) の方法 (Windows 実機 guest/wasapiservice.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, SingleBits, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::enumeration::done;
use super::pending::{Pending, operation, resumed};
use super::services::stream;
use super::{AudioCase, E_INVALIDARG, E_POINTER, Endpoints, S_OK, Wanting, put};
use crate::wasapi::stream::volume::{Master, accepted};

/// NULL の出力先を断る RPC の番号 (HRESULT_FROM_WIN32(RPC_X_NULL_REF_POINTER))。
const NULL_REFERENCE: u32 = 0x8007_06f4;

operation!(
    /// ISimpleAudioVolume::SetMasterVolume。
    SetMasterVolume, (ComObject, SingleBits, Va), set_master_volume
);
operation!(
    /// ISimpleAudioVolume::GetMasterVolume。
    GetMasterVolume, (ComObject, Va), get_master_volume
);
operation!(
    /// ISimpleAudioVolume::SetMute。
    SetMute, (ComObject, ValueType, Va), set_mute
);
operation!(
    /// ISimpleAudioVolume::GetMute。
    GetMute, (ComObject, Va), get_mute
);
operation!(
    /// IAudioStreamVolume::GetChannelCount。
    GetChannelCount, (ComObject, Va), get_channel_count
);
operation!(
    /// IAudioStreamVolume::SetChannelVolume。
    SetChannelVolume, (ComObject, ValueType, SingleBits), set_channel_volume
);
operation!(
    /// IAudioStreamVolume::GetChannelVolume。
    GetChannelVolume, (ComObject, ValueType, Va), get_channel_volume
);
operation!(
    /// IAudioStreamVolume::SetAllVolumes。
    SetAllVolumes, (ComObject, ValueType, Va), set_all_volumes
);
operation!(
    /// IAudioStreamVolume::GetAllVolumes。
    GetAllVolumes, (ComObject, ValueType, Va), get_all_volumes
);

/// サービス `this` のセッションの GUID と音量。
fn session(state: &mut Endpoints<'_>, this: u32) -> Result<([u8; 16], Master), Halt> {
    let session = stream(state, this)?.session;
    Ok((session, state.audio.sessions.get(&session).copied().absent_default(Absent::Unset)))
}

/// セッション `session` の音量を `master` にして、そのセッションの流れに伝える。
fn retune(state: &mut Endpoints<'_>, session: [u8; 16], master: Master) {
    state.audio.sessions.insert(session, master);
    for stream in state.audio.streams.values_mut().filter(|stream| stream.session == session) {
        stream.master = master;
    }
}

fn set_master_volume(mut state: Endpoints<'_>, (this, level, _): (ComObject, SingleBits, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let (guid, mut master) = session(&mut state, this.0)?;
    if !accepted(level.0) {
        return Ok(done(E_INVALIDARG));
    }
    master.level = level.0;
    retune(&mut state, guid, master);
    Ok(done(S_OK))
}

fn get_master_volume(mut state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let (_, master) = session(&mut state, this.0)?;
    tell(state, out, master.level, NULL_REFERENCE)
}

fn set_mute(mut state: Endpoints<'_>, (this, muted, _): (ComObject, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let (guid, mut master) = session(&mut state, this.0)?;
    master.muted = muted.0;
    retune(&mut state, guid, master);
    Ok(done(S_OK))
}

fn get_mute(mut state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let (_, master) = session(&mut state, this.0)?;
    tell(state, out, master.muted, NULL_REFERENCE)
}

/// 出力先 `out` へ `value` を書く。NULL は `null` の番号。
fn tell(mut state: Endpoints<'_>, out: Va, value: u32, null: u32) -> Result<Step<Wanting, Pending>, Halt> {
    if out.get() == 0 {
        return Ok(done(null));
    }
    put(&mut state.guest, out, &value.to_le_bytes())?;
    Ok(done(S_OK))
}

fn get_channel_count(mut state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let count = u32::from(stream(&mut state, this.0)?.layout.channels);
    tell(state, out, count, E_POINTER)
}

fn set_channel_volume(mut state: Endpoints<'_>, (this, index, level): (ComObject, ValueType, SingleBits)) -> Result<Step<Wanting, Pending>, Halt> {
    let stream = stream(&mut state, this.0)?;
    let channel = usize::try_from(index.0).ok().and_then(|index| stream.channels.get_mut(index));
    let Some(channel) = channel.filter(|_| accepted(level.0)) else { return Ok(done(E_INVALIDARG)) };
    *channel = level.0;
    Ok(done(S_OK))
}

fn get_channel_volume(mut state: Endpoints<'_>, (this, index, out): (ComObject, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let stream = stream(&mut state, this.0)?;
    let channel = usize::try_from(index.0).ok().and_then(|index| stream.channels.get(index)).copied();
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    let Some(level) = channel else {
        put(&mut state.guest, out, &0_u32.to_le_bytes())?;
        return Ok(done(E_INVALIDARG));
    };
    tell(state, out, level, E_POINTER)
}

fn set_all_volumes(mut state: Endpoints<'_>, (this, count, levels): (ComObject, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let channels = stream(&mut state, this.0)?.channels.len();
    if levels.get() == 0 {
        return Ok(done(E_POINTER));
    }
    if usize::try_from(count.0).ok() != Some(channels) {
        return Ok(done(E_INVALIDARG));
    }
    let bytes = refuse_fault(state.guest.read_vec(levels, channels.saturating_mul(4)), AudioCase::UnreadableArgument)?;
    let given: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    if !given.iter().copied().all(accepted) {
        return Ok(done(E_INVALIDARG));
    }
    stream(&mut state, this.0)?.channels = given;
    Ok(done(S_OK))
}

fn get_all_volumes(mut state: Endpoints<'_>, (this, count, out): (ComObject, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let held = stream(&mut state, this.0)?.channels.clone();
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    if usize::try_from(count.0).ok() != Some(held.len()) {
        return Ok(done(E_INVALIDARG));
    }
    let bytes: Vec<u8> = held.into_iter().flat_map(u32::to_le_bytes).collect();
    put(&mut state.guest, out, &bytes)?;
    Ok(done(S_OK))
}
