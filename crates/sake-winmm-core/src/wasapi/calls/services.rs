//! クライアントのサービス: GetService と、時計 (IAudioClock・IAudioClock2)・セッションの音量 (ISimpleAudioVolume)・流れの音量
//! (IAudioStreamVolume) の方法 (Windows 実機 guest/wasapiservice.golden)。

use sake_core::end::Broken;
use sake_kernel32_core::ticks::performance_count;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::enumeration::done;
use super::pending::{Pending, operation, resumed};
use super::streaming::NOT_INITIALIZED;
use super::{AudioCase, E_INVALIDARG, E_NOINTERFACE, E_POINTER, Endpoints, S_OK, Wanting, put, refused, thing};
use crate::wasapi::format::RATE;
use crate::wasapi::objects::{Thing, Wanted};
use crate::wasapi::stream::Stream;
use crate::wasapi::stream::volume::accepted;

/// AUDCLNT_E_WRONG_ENDPOINT_TYPE。
const WRONG_ENDPOINT_TYPE: u32 = 0x8889_0003;
/// NULL の出力先を断る RPC の番号 (HRESULT_FROM_WIN32(RPC_X_NULL_REF_POINTER))。
const NULL_REFERENCE: u32 = 0x8007_06f4;
/// AUDIOCLOCK_CHARACTERISTIC_FIXED_FREQ。
const FIXED_FREQUENCY: u32 = 1;

/// 最後のエラーを 0 にするか (`clears`) を付けた答え。
const fn answered(code: u32, clears: bool) -> Step<Wanting, Pending> {
    Step::Done(if clears { Answer::fail(WinError::SUCCESS, code) } else { Answer::new(code) })
}

/// サービス `thing` を覚える、流れの欄。
const fn slot(stream: &mut Stream, thing: Thing) -> Option<&mut Option<u32>> {
    match thing {
        Thing::Render(_) => Some(&mut stream.render),
        Thing::Clock(_) => Some(&mut stream.clock),
        Thing::Simple(_) => Some(&mut stream.simple),
        Thing::Levels(_) => Some(&mut stream.levels),
        Thing::Enumerator | Thing::Collection(_) | Thing::Device(_) | Thing::Store | Thing::Client => None,
    }
}

/// `iid` のサービスを `out` へ渡す。サービスは生きている間は同じ物で、参照を増やす。
pub(super) fn serve(mut state: Endpoints<'_>, client: u32, iid: Va, out: Va) -> Result<Step<Wanting, Pending>, Halt> {
    let bytes = refuse_fault(state.guest.read::<16>(iid), AudioCase::UnreadableArgument)?;
    // プロセスで初めに IAudioClock を尋ねる GetService は、最後のエラーを 0 にする。
    let first = Wanted::of(&bytes) == Some(Wanted::Clock) && !core::mem::replace(&mut state.audio.clocked, true);
    let Some(stream) = state.audio.streams.get_mut(&client) else { return Ok(answered(refused(&mut state.guest, out, NOT_INITIALIZED)?, first)) };
    let thing = match Wanted::of(&bytes).ok_or(Halt::Refused(AudioCase::Interface.into()))? {
        Wanted::Render => Thing::Render(client),
        Wanted::Clock => Thing::Clock(client),
        Wanted::Simple => Thing::Simple(client),
        Wanted::Levels => Thing::Levels(client),
        Wanted::Capture => return Ok(answered(refused(&mut state.guest, out, WRONG_ENDPOINT_TYPE)?, first)),
        Wanted::Unknown | Wanted::Client => return Ok(answered(refused(&mut state.guest, out, E_NOINTERFACE)?, first)),
        Wanted::Client2 | Wanted::Client3 | Wanted::Clock2 | Wanted::Enumerator | Wanted::Collection | Wanted::Device | Wanted::Endpoint | Wanted::Store => return Err(Halt::Refused(AudioCase::Interface.into())),
    };
    let held = slot(stream, thing).and_then(|slot| *slot);
    let Some(kept) = held else {
        // プロセスで初めのセッションの音量も、最後のエラーを 0 にする。
        let leveled = matches!(thing, Thing::Simple(_)) && !core::mem::replace(&mut state.audio.leveled, true);
        return Ok(Step::Ask(Wanting::Make(thing), Pending::Service { thing, clears: first || leveled, client, out: out.get() }));
    };
    state.audio.things.add(kept)?;
    put(&mut state.guest, out, &kept.to_le_bytes())?;
    Ok(answered(S_OK, first))
}

/// 作ったサービス。
pub(super) struct Made {
    /// 種類。
    pub thing: Thing,
    /// クライアント。
    pub client: u32,
    /// 区画。
    pub address: u32,
    /// 最後のエラーを 0 にするか。
    pub clears: bool,
}

/// 作ったサービスをクライアントに持たせて `out` へ書く。
pub(super) fn served(mut state: Endpoints<'_>, Made { thing, client, address, clears }: Made, out: Va) -> Result<Step<Wanting, Pending>, Halt> {
    state.audio.things.insert(address, thing);
    state.audio.things.add(client)?;
    let stream = state.audio.streams.get_mut(&client).ok_or(Halt::Broken(Broken::State("用意した流れが無い")))?;
    *slot(stream, thing).ok_or(Halt::Broken(Broken::State("サービスでないオブジェクト")))? = Some(address);
    put(&mut state.guest, out, &address.to_le_bytes())?;
    Ok(answered(S_OK, clears))
}

/// サービス `this` のクライアントと種類。
fn service(state: &Endpoints<'_>, this: u32) -> Result<(u32, Thing), Halt> {
    let (_, thing) = thing(state.audio, this)?;
    match thing {
        Thing::Clock(client) | Thing::Simple(client) | Thing::Levels(client) => Ok((client, thing)),
        Thing::Render(_) | Thing::Enumerator | Thing::Collection(_) | Thing::Device(_) | Thing::Store | Thing::Client => Err(Halt::Refused(AudioCase::NotObject.into())),
    }
}

/// サービス `this` の流れ。
fn stream<'a>(state: &'a mut Endpoints<'_>, this: u32) -> Result<&'a mut Stream, Halt> {
    let (client, _) = service(state, this)?;
    state.audio.streams.get_mut(&client).ok_or(Halt::Broken(Broken::State("サービスのクライアントの流れが無い")))
}

operation!(
    /// IAudioClock::GetFrequency。
    GetFrequency, (ComObject, Va), get_frequency
);
operation!(
    /// IAudioClock::GetPosition。
    GetPosition, (ComObject, Va, Va), get_position
);
operation!(
    /// IAudioClock::GetCharacteristics。
    GetCharacteristics, (ComObject, Va), get_characteristics
);
operation!(
    /// IAudioClock2::GetDevicePosition。
    GetDevicePosition, (ComObject, Va, Va), get_device_position
);
operation!(
    /// ISimpleAudioVolume::SetMasterVolume。
    SetMasterVolume, (ComObject, ValueType, Va), set_master_volume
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
    SetChannelVolume, (ComObject, ValueType, ValueType), set_channel_volume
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

fn get_frequency(mut state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let stream = stream(&mut state, this.0)?;
    let bytes = u64::from(stream.layout.bytes(stream.rate()).ok_or(Halt::Broken(Broken::State("一秒のバイト数")))?);
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    put(&mut state.guest, out, &bytes.to_le_bytes())?;
    Ok(done(S_OK))
}

/// 位置 `position` と今の時刻 (100 ナノ秒) を書く。時刻の出力先は無くてもよい。
fn report(mut state: Endpoints<'_>, position: u64, [out, time]: [Va; 2]) -> Result<Step<Wanting, Pending>, Halt> {
    // 時刻は QueryPerformanceCounter と同じ 100 ナノ秒の時計。
    let now = performance_count(state.now);
    put(&mut state.guest, out, &position.to_le_bytes())?;
    if time.get() != 0 {
        put(&mut state.guest, time, &now.to_le_bytes())?;
    }
    Ok(done(S_OK))
}

fn get_position(mut state: Endpoints<'_>, (this, out, time): (ComObject, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let now = state.now;
    let stream = stream(&mut state, this.0)?;
    let frame = u64::from(stream.layout.bytes(1).ok_or(Halt::Broken(Broken::State("フレームのバイト数")))?);
    let position = stream.position(now).saturating_mul(frame);
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    report(state, position, [out, time])
}

fn get_characteristics(mut state: Endpoints<'_>, (this, out): (ComObject, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    service(&state, this.0)?;
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    put(&mut state.guest, out, &FIXED_FREQUENCY.to_le_bytes())?;
    Ok(done(S_OK))
}

fn get_device_position(mut state: Endpoints<'_>, (this, out, time): (ComObject, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let now = state.now;
    let stream = stream(&mut state, this.0)?;
    // 周波数を変換する流れの装置の位置は測っていない。
    if stream.rate() != RATE {
        return Err(Halt::Refused(AudioCase::DevicePosition.into()));
    }
    let position = stream.device_position(now);
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    report(state, position, [out, time])
}

/// サービス `this` のセッションの GUID と音量。
fn session(state: &mut Endpoints<'_>, this: u32) -> Result<([u8; 16], crate::wasapi::stream::volume::Master), Halt> {
    let session = stream(state, this)?.session;
    Ok((session, state.audio.sessions.get(&session).copied().absent_default(Absent::Unset)))
}

/// セッション `session` の音量を `master` にして、そのセッションの流れに伝える。
fn retune(state: &mut Endpoints<'_>, session: [u8; 16], master: crate::wasapi::stream::volume::Master) {
    state.audio.sessions.insert(session, master);
    for stream in state.audio.streams.values_mut().filter(|stream| stream.session == session) {
        stream.master = master;
    }
}

fn set_master_volume(mut state: Endpoints<'_>, (this, level, _): (ComObject, ValueType, Va)) -> Result<Step<Wanting, Pending>, Halt> {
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

fn set_channel_volume(mut state: Endpoints<'_>, (this, index, level): (ComObject, ValueType, ValueType)) -> Result<Step<Wanting, Pending>, Halt> {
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
