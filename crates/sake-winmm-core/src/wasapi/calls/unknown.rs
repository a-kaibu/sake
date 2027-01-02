//! 音の終端の COM の物の IUnknown。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Slot;
use sake_winapi::portable::{InterfaceAt, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::listeners::{counted, withdraw};
use super::{AudioCase, E_NOINTERFACE, Endpoints, Gone, S_OK, Wanting, give, refused, thing};
use crate::wasapi::audio::Audio;
use crate::wasapi::objects::{Face, Thing, Wanted};
use crate::wasapi::stream::Stream;

/// QueryInterface の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Queried {
    /// 主なポインタ。
    main: u32,
    /// 出力先。
    out: WordOut,
    /// 作る面。
    face: Face,
}

/// 参照を一つ増やして `found` を書き、S_OK。
fn hand(state: &mut Endpoints<'_>, Queried { main, out, .. }: Queried, found: u32) -> Result<Step<Wanting, Queried>, Halt> {
    state.audio.things.add(main)?;
    give(&mut state.guest, out, found)?;
    Ok(Step::Done(Answer::new(S_OK)))
}

/// IUnknown::QueryInterface。
pub struct QueryInterface;

impl Operation for QueryInterface {
    type Args = (ComObject, Va, WordOut);
    type State<'a> = Endpoints<'a>;
    type Ask = Wanting;
    type Next = Queried;

    fn start(mut state: Endpoints<'_>, (this, iid, out): Self::Args) -> Result<Step<Wanting, Queried>, Halt> {
        let (main, thing) = thing(state.audio, this.0)?;
        let bytes = refuse_fault(state.guest.read::<16>(iid), AudioCase::UnreadableArgument)?;
        let wanted = Wanted::of(&bytes).ok_or(Halt::Refused(AudioCase::Interface.into()))?;
        let face = thing.face(wanted);
        let queried = Queried { main, out, face };
        match face {
            Face::Main => hand(&mut state, queried, main),
            Face::Second | Face::Third => {
                let held = state.audio.seconds.iter().find(|(_, held)| **held == (main, face)).map(|(other, _)| *other);
                match held {
                    Some(other) => hand(&mut state, queried, other),
                    None => Ok(Step::Ask(Wanting::MakeFace { thing, face }, queried)),
                }
            }
            Face::Refused => Ok(Step::Done(Answer::new(refused(&mut state.guest, out, E_NOINTERFACE)?))),
        }
    }

    fn resume(mut state: Endpoints<'_>, queried: Queried, address: u32) -> Result<Step<Wanting, Queried>, Halt> {
        state.audio.seconds.insert(address, (queried.main, queried.face));
        hand(&mut state, queried, address)
    }
}

/// IUnknown::AddRef。
pub struct AddRef;

impl Operation for AddRef {
    type Args = (ComObject,);
    type State<'a> = Endpoints<'a>;
    type Ask = Wanting;
    type Next = Queried;

    fn start(state: Endpoints<'_>, (this,): Self::Args) -> Result<Step<Wanting, Queried>, Halt> {
        let (main, _) = thing(state.audio, this.0)?;
        Ok(Step::Done(Answer::new(state.audio.things.add(main)?)))
    }

    fn resume(_: Endpoints<'_>, queried: Queried, _: u32) -> Result<Step<Wanting, Queried>, Halt> {
        Ok(Step::Done(Answer::new(queried.main)))
    }
}

/// クライアント `client` のサービスが使う流れ。
fn served(audio: &mut Audio, client: u32) -> Result<&mut Stream, Halt> {
    audio.streams.get_mut(&client).ok_or(Halt::Broken(sake_core::end::Broken::State("サービスのクライアントの流れが無い")))
}

/// 参照の無くなったオブジェクト `thing` を表から外して、後片付けを返す。
fn forget(state: &mut Endpoints<'_>, main: u32, thing: Thing) -> Result<Gone, Halt> {
    let audio = &mut *state.audio;
    let mut gone = Gone { wake: None, stream: None, others: Vec::new(), main };
    match thing {
        Thing::Client => {
            if let Some(pacer) = audio.pacers.values_mut().find(|pacer| pacer.serves(main)) {
                pacer.client = None;
                gone.wake = Some(pacer.wake);
            }
            audio.chosen.remove(&main);
            gone.stream = audio.streams.remove(&main).map(|stream| (main, stream));
        }
        Thing::Enumerator => audio.enumerator = None,
        Thing::Render(client) => served(audio, client)?.render = None,
        Thing::Clock(client) => served(audio, client)?.clock = None,
        Thing::Simple(client) => served(audio, client)?.simple = None,
        Thing::Levels(client) => served(audio, client)?.levels = None,
        Thing::Collection(_) | Thing::Device(_) | Thing::Store | Thing::Volume => {}
    }
    for (other, (held, _)) in &audio.seconds {
        if *held == main {
            gone.others.push(*other);
        }
    }
    for other in &gone.others {
        audio.seconds.remove(other);
    }
    Ok(gone)
}

/// Release の残りの数と、消えた音量の物の通知の相手のうち、まだ Release していないもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Released {
    /// 残りの数。
    refs: u32,
    /// Release する相手。
    listeners: Vec<InterfaceAt>,
}

/// IUnknown::Release — 0 になれば消し、持っていた参照も減らす。
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Endpoints<'a>;
    type Ask = Wanting;
    type Next = Released;

    fn start(mut state: Endpoints<'_>, (this,): Self::Args) -> Result<Step<Wanting, Released>, Halt> {
        let (main, _) = thing(state.audio, this.0)?;
        let (refs, removed) = state.audio.things.release(main)?;
        let mut left: Vec<(u32, Thing)> = removed.map(|thing| (main, thing)).into_iter().collect();
        let mut gone = Vec::new();
        let mut listeners = Vec::new();
        while let Some((address, thing)) = left.pop() {
            if thing == Thing::Volume {
                listeners.extend(withdraw(state.audio, |held| held.object == address));
            }
            gone.push(forget(&mut state, address, thing)?);
            for held in thing.holds().into_iter().flatten() {
                left.extend(state.audio.things.release(held)?.1.map(|thing| (held, thing)));
            }
        }
        if gone.is_empty() {
            return Ok(Step::Done(Answer::new(refs)));
        }
        Ok(Step::Ask(Wanting::Dispose(gone), Released { refs, listeners }))
    }

    fn resume(mut state: Endpoints<'_>, Released { refs, mut listeners }: Released, _: u32) -> Result<Step<Wanting, Released>, Halt> {
        let Some(listener) = listeners.pop() else { return Ok(Step::Done(Answer::new(refs))) };
        let call = counted(&mut state.guest, listener, Slot::RELEASE)?;
        Ok(Step::Ask(call, Released { refs, listeners }))
    }
}
