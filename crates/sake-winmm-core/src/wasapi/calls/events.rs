//! IAudioClient::SetEventHandle: 知らせのイベントを持つ知らせのスレッドを作ることを頼む。

use sake_kernel32_core::handles::{Handles, Object};
use sake_winapi::args::{ComObject, Handle};
use sake_winapi::step::{Halt, Operation, Step};

use super::enumeration::done;
use super::pending::Pending;
use super::streaming::NOT_INITIALIZED;
use super::{AudioCase, E_INVALIDARG, S_OK, Wanting, thing};
use crate::wasapi::audio::Audio;
use crate::wasapi::objects::Thing;

/// E_HANDLE。
const E_HANDLE: u32 = 0x8007_0006;
/// HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND)。
const FILE_NOT_FOUND: u32 = 0x8007_0002;
/// E_UNEXPECTED (二度目の SetEventHandle)。
const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// AUDCLNT_E_EVENTHANDLE_NOT_EXPECTED。
const HANDLE_NOT_EXPECTED: u32 = 0x8889_0011;

/// SetEventHandle の借りるもの。
pub struct Listening<'a> {
    /// 音の終端の状態。
    pub audio: &'a Audio,
    /// プロセスのハンドル表。
    pub handles: &'a Handles,
}

/// IAudioClient::SetEventHandle。
pub struct SetEventHandle;

impl Operation for SetEventHandle {
    type Args = (ComObject, Handle);
    type State<'a> = Listening<'a>;
    type Ask = Wanting;
    type Next = Pending;

    fn start(state: Listening<'_>, args: (ComObject, Handle)) -> Result<Step<Wanting, Pending>, Halt> {
        set_event_handle(&state, args)
    }

    fn resume(_: Listening<'_>, _: Pending, _: u32) -> Result<Step<Wanting, Pending>, Halt> {
        Ok(done(S_OK))
    }
}

fn set_event_handle(state: &Listening<'_>, (this, event): (ComObject, Handle)) -> Result<Step<Wanting, Pending>, Halt> {
    let (client, Thing::Client) = thing(state.audio, this.0)? else { return Err(Halt::Refused(AudioCase::NotObject.into())) };
    if event.0 == 0 {
        return Ok(done(E_INVALIDARG));
    }
    let found = state.handles.get(event);
    let missing = found.is_none();
    let object = if let Some(Object::Event(event)) = found { Some(event.object) } else { None };
    if object.is_none() && !missing {
        return Err(Halt::Refused(AudioCase::Event.into()));
    }
    let evented = state.audio.streams.get(&client).map(|stream| stream.evented);
    let object = match (evented, object) {
        (None, Some(_)) => return Ok(done(NOT_INITIALIZED)),
        (Some(false), Some(_)) => return Ok(done(HANDLE_NOT_EXPECTED)),
        (Some(true), None) => return Ok(done(E_HANDLE)),
        (None | Some(false), None) => return Err(Halt::Refused(AudioCase::Event.into())),
        (Some(true), Some(object)) => object,
    };
    // 二度目の用意を断った流れは、知らせのイベントを受けない (guest/wasapiclient3.golden の later.again と later.classic)。
    if state.audio.streams.get(&client).is_some_and(|stream| stream.refused_again) {
        return Ok(done(FILE_NOT_FOUND));
    }
    if state.audio.pacers.values().any(|pacer| pacer.serves(client)) {
        return Ok(done(E_UNEXPECTED));
    }
    Ok(Step::Ask(Wanting::Pace { client, event: object }, Pending::Woken))
}

#[cfg(test)]
mod tests;
