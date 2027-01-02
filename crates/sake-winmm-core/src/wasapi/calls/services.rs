//! クライアントのサービス: GetService と、時計 (IAudioClock・IAudioClock2) の方法 (Windows 実機 guest/wasapiservice.golden)。

use sake_core::end::Broken;
use sake_kernel32_core::ticks::performance_count;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::enumeration::done;
use super::pending::{Pending, operation, resumed};
use super::streaming::NOT_INITIALIZED;
use super::{AudioCase, E_NOINTERFACE, E_POINTER, Endpoints, S_OK, Wanting, give, put, refused, thing};
use crate::wasapi::format::RATE;
use crate::wasapi::objects::{Thing, Wanted};
use crate::wasapi::stream::Stream;

/// AUDCLNT_E_WRONG_ENDPOINT_TYPE。
const WRONG_ENDPOINT_TYPE: u32 = 0x8889_0003;
/// AUDIOCLOCK_CHARACTERISTIC_FIXED_FREQ。
const FIXED_FREQUENCY: u32 = 1;

/// 最後のエラーを 0 にするか (`clears`) を付けた答え。
pub(super) const fn answered(code: u32, clears: bool) -> Step<Wanting, Pending> {
    Step::Done(if clears { Answer::fail(WinError::SUCCESS, code) } else { Answer::new(code) })
}

/// サービス `thing` を覚える、流れの欄。
const fn slot(stream: &mut Stream, thing: Thing) -> Option<&mut Option<u32>> {
    match thing {
        Thing::Render(_) => Some(&mut stream.render),
        Thing::Clock(_) => Some(&mut stream.clock),
        Thing::Simple(_) => Some(&mut stream.simple),
        Thing::Levels(_) => Some(&mut stream.levels),
        Thing::Enumerator | Thing::Collection(_) | Thing::Device(_) | Thing::Store | Thing::Client | Thing::Volume => None,
    }
}

/// `iid` のサービスを `out` へ渡す。サービスは生きている間は同じ物で、参照を増やす。
pub(super) fn serve(mut state: Endpoints<'_>, client: u32, iid: Va, out: WordOut) -> Result<Step<Wanting, Pending>, Halt> {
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
        Wanted::Client2 | Wanted::Client3 | Wanted::Clock2 | Wanted::Enumerator | Wanted::Collection | Wanted::Device | Wanted::Endpoint | Wanted::Store | Wanted::Volume | Wanted::VolumeEx => return Err(Halt::Refused(AudioCase::Interface.into())),
    };
    let held = slot(stream, thing).and_then(|slot| *slot);
    let Some(kept) = held else {
        // プロセスで初めのセッションの音量も、最後のエラーを 0 にする。
        let leveled = matches!(thing, Thing::Simple(_)) && !core::mem::replace(&mut state.audio.leveled, true);
        return Ok(Step::Ask(Wanting::Make(thing), Pending::Service { thing, clears: first || leveled, client, out }));
    };
    state.audio.things.add(kept)?;
    give(&mut state.guest, out, kept)?;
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
pub(super) fn served(mut state: Endpoints<'_>, Made { thing, client, address, clears }: Made, out: WordOut) -> Result<Step<Wanting, Pending>, Halt> {
    state.audio.things.insert(address, thing);
    state.audio.things.add(client)?;
    let stream = state.audio.streams.get_mut(&client).ok_or(Halt::Broken(Broken::State("用意した流れが無い")))?;
    *slot(stream, thing).ok_or(Halt::Broken(Broken::State("サービスでないオブジェクト")))? = Some(address);
    give(&mut state.guest, out, address)?;
    Ok(answered(S_OK, clears))
}

/// サービス `this` のクライアントと種類。
pub(super) fn service(state: &Endpoints<'_>, this: u32) -> Result<(u32, Thing), Halt> {
    let (_, thing) = thing(state.audio, this)?;
    match thing {
        Thing::Clock(client) | Thing::Simple(client) | Thing::Levels(client) => Ok((client, thing)),
        Thing::Render(_) | Thing::Enumerator | Thing::Collection(_) | Thing::Device(_) | Thing::Store | Thing::Client | Thing::Volume => Err(Halt::Refused(AudioCase::NotObject.into())),
    }
}

/// サービス `this` の流れ。
pub(super) fn stream<'a>(state: &'a mut Endpoints<'_>, this: u32) -> Result<&'a mut Stream, Halt> {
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
