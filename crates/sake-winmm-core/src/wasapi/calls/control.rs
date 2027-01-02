//! IAudioClient の開始・停止と、出力の面を渡す方法。装置を今まで進めてから行う。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Halt, Operation, Step};

use super::enumeration::done;
use super::pending::{operation, Pending, resumed};
use super::formats::{S_FALSE, client};
use super::streaming::{NOT_INITIALIZED, Then, caught};
use super::{E_POINTER, Endpoints, S_OK, Wanting};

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
    GetService, (ComObject, Va, WordOut), get_service
);

fn start(state: Endpoints<'_>, (this,): (ComObject,)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    caught(state, client, Then::Start { client })
}

fn stop(state: Endpoints<'_>, (this,): (ComObject,)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    caught(state, client, Then::Stop { client })
}

fn get_service(state: Endpoints<'_>, (this, iid, out): (ComObject, Va, WordOut)) -> Result<Step<Wanting, Pending>, Halt> {
    let client = client(&state, this.0)?;
    if out.at().get() == 0 {
        return Ok(done(E_POINTER));
    }
    caught(state, client, Then::Service { client, iid: iid.get(), out })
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
        Some(stream) => if stream.stop(now) { S_OK } else { S_FALSE },
    };
    let Some(pacer) = state.audio.pacers.values_mut().find(|pacer| pacer.serves(client)).filter(|_| answer == S_OK) else { return done(answer) };
    pacer.beat.stop(now);
    Step::Ask(Wanting::Wake(pacer.wake), Pending::Woken)
}

#[cfg(test)]
mod tests;
