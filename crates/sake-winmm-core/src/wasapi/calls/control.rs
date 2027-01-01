//! IAudioClient の開始・停止と、出力の面を渡す方法。装置を今まで進めてから行う。

use sake_core::end::Broken;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step, refuse_fault};

use super::enumeration::done;
use super::pending::{operation, Pending, resumed};
use super::formats::{S_FALSE, client};
use super::streaming::{NOT_INITIALIZED, Then, caught};
use super::{AudioCase, E_NOINTERFACE, E_POINTER, Endpoints, S_OK, Wanting, put, refused};
use crate::wasapi::objects::{Thing, Wanted};

/// AUDCLNT_E_WRONG_ENDPOINT_TYPE。
const WRONG_ENDPOINT_TYPE: u32 = 0x8889_0003;
/// AUDCLNT_E_NOT_STOPPED。
const NOT_STOPPED: u32 = 0x8889_0005;
/// AUDCLNT_E_EVENTHANDLE_NOT_SET。
const HANDLE_NOT_SET: u32 = 0x8889_0014;

operation!(
    /// IAudioClient::Start。
    Start, (ComObject,), start
);
operation!(
    /// IAudioClient::Stop。
    Stop, (ComObject,), stop
);
operation!(
    /// IAudioClient::GetService。
    GetService, (ComObject, Va, Va), get_service
);

fn start(state: Endpoints<'_>, (this,): (ComObject,)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    caught(state, client, Then::Start { client })
}

fn stop(state: Endpoints<'_>, (this,): (ComObject,)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    caught(state, client, Then::Stop { client })
}

fn get_service(state: Endpoints<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    if out.get() == 0 {
        return Ok(done(E_POINTER));
    }
    caught(state, client, Then::Service { client, iid: iid.get(), out: out.get() })
}

/// 鳴らし始める。知らせを使う流れは、知らせのイベントが要る。
pub(super) fn begin(state: Endpoints<'_>, client: u32) -> Step<Wanting, Pending> {
    let now = state.now;
    let waiting = state.audio.pacers.values().any(|pacer| pacer.serves(client));
    let answer = match state.audio.streams.get_mut(&client) {
        None => NOT_INITIALIZED,
        Some(stream) if stream.evented && !waiting => HANDLE_NOT_SET,
        Some(stream) => if stream.start(now) { S_OK } else { NOT_STOPPED },
    };
    let Some(pacer) = state.audio.pacers.values_mut().find(|pacer| pacer.serves(client)).filter(|_| answer == S_OK) else { return done(answer) };
    pacer.beat.start(now);
    Step::Ask(Wanting::Wake(pacer.wake), Pending::Woken)
}

/// 溜まりを残して止める。
pub(super) fn halt(state: Endpoints<'_>, client: u32) -> Step<Wanting, Pending> {
    let now = state.now;
    let answer = match state.audio.streams.get_mut(&client) {
        None => NOT_INITIALIZED,
        Some(stream) => if stream.stop() { S_OK } else { S_FALSE },
    };
    let Some(pacer) = state.audio.pacers.values_mut().find(|pacer| pacer.serves(client)).filter(|_| answer == S_OK) else { return done(answer) };
    pacer.beat.stop(now);
    Step::Ask(Wanting::Wake(pacer.wake), Pending::Woken)
}

/// `iid` のサービスを `out` へ渡す。出力の面は生きている間は同じ物で、参照を増やす。
pub(super) fn serve(mut state: Endpoints<'_>, client: u32, iid: Va, out: Va) -> Result<Step<Wanting, Pending>, Halt> {
    let Some(stream) = state.audio.streams.get(&client) else { return Ok(done(refused(&mut state.guest, out, NOT_INITIALIZED)?)) };
    let held = stream.render;
    let bytes = refuse_fault(state.guest.read::<16>(iid), AudioCase::UnreadableArgument)?;
    let answer = match Wanted::of(&bytes).ok_or(Halt::Refused(AudioCase::Interface.into()))? {
        Wanted::Render => None,
        Wanted::Capture => Some(WRONG_ENDPOINT_TYPE),
        Wanted::Unknown | Wanted::Client => Some(E_NOINTERFACE),
        Wanted::Client2 | Wanted::Client3 | Wanted::Enumerator | Wanted::Collection | Wanted::Device | Wanted::Endpoint | Wanted::Store => return Err(Halt::Refused(AudioCase::Interface.into())),
    };
    if let Some(answer) = answer {
        return Ok(done(refused(&mut state.guest, out, answer)?));
    }
    let Some(render) = held else { return Ok(Step::Ask(Wanting::Make(Thing::Render(client)), Pending::Service { client, out: out.get() })) };
    state.audio.things.add(render)?;
    put(&mut state.guest, out, &render.to_le_bytes())?;
    Ok(done(S_OK))
}

/// 作った出力の面 `render` をクライアント `client` に持たせて `out` へ書く。
pub(super) fn served(mut state: Endpoints<'_>, client: u32, render: u32, out: Va) -> Result<Step<Wanting, Pending>, Halt> {
    state.audio.things.insert(render, Thing::Render(client));
    state.audio.things.add(client)?;
    state.audio.streams.get_mut(&client).ok_or(Halt::Broken(Broken::State("用意した流れが無い")))?.render = Some(render);
    put(&mut state.guest, out, &render.to_le_bytes())?;
    Ok(done(S_OK))
}

#[cfg(test)]
mod tests;
