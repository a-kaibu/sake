//! 音の終端の COM の物の IUnknown。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{AudioCase, E_NOINTERFACE, Endpoints, Gone, S_OK, Wanting, put, refused, thing};
use crate::wasapi::objects::{Face, Thing, Wanted};

/// QueryInterface の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Queried {
    /// 主なポインタ。
    main: u32,
    /// 出力先。
    out: u32,
}

/// 参照を一つ増やして `found` を書き、S_OK。
fn hand(state: &mut Endpoints<'_>, Queried { main, out }: Queried, found: u32) -> Result<Step<Wanting, Queried>, Halt> {
    state.audio.things.add(main)?;
    put(&mut state.guest, Va::new(out), &found.to_le_bytes())?;
    Ok(Step::Done(Answer::new(S_OK)))
}

/// IUnknown::QueryInterface。
pub struct QueryInterface;

impl Operation for QueryInterface {
    type Args = (ComObject, Va, Va);
    type State<'a> = Endpoints<'a>;
    type Ask = Wanting;
    type Next = Queried;

    fn start(mut state: Endpoints<'_>, (this, iid, out): Self::Args) -> Result<Step<Wanting, Queried>, Halt> {
        let (main, thing) = thing(state.audio, this.0)?;
        let bytes = refuse_fault(state.guest.read::<16>(iid), AudioCase::UnreadableArgument)?;
        let wanted = Wanted::of(&bytes).ok_or(Halt::Refused(AudioCase::Interface.into()))?;
        let queried = Queried { main, out: out.get() };
        match thing.face(wanted) {
            Face::Main => hand(&mut state, queried, main),
            Face::Second => {
                let held = state.audio.seconds.iter().find(|(_, held)| **held == main).map(|(second, _)| *second);
                match held {
                    Some(second) => hand(&mut state, queried, second),
                    None => Ok(Step::Ask(Wanting::MakeSecond(thing), queried)),
                }
            }
            Face::Refused => Ok(Step::Done(Answer::new(refused(&mut state.guest, out, E_NOINTERFACE)?))),
        }
    }

    fn resume(mut state: Endpoints<'_>, queried: Queried, address: u32) -> Result<Step<Wanting, Queried>, Halt> {
        state.audio.seconds.insert(address, queried.main);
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

/// 参照の無くなったオブジェクト `thing` を表から外して、後片付けを返す。
fn forget(state: &mut Endpoints<'_>, main: u32, thing: Thing) -> Result<Gone, Halt> {
    let audio = &mut *state.audio;
    let mut gone = Gone { wake: None, stream: None, second: None, main };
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
        Thing::Render(client) => audio.streams.get_mut(&client).ok_or(Halt::Broken(sake_core::end::Broken::State("出力の面のクライアントの流れが無い")))?.render = None,
        Thing::Collection(_) | Thing::Device(_) | Thing::Store => {}
    }
    gone.second = audio.seconds.iter().find(|(_, held)| **held == main).map(|(second, _)| *second);
    if let Some(second) = gone.second {
        audio.seconds.remove(&second);
    }
    Ok(gone)
}

/// Release の残りの数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Released {
    /// 残りの数。
    refs: u32,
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
        while let Some((address, thing)) = left.pop() {
            gone.push(forget(&mut state, address, thing)?);
            for held in thing.holds().into_iter().flatten() {
                left.extend(state.audio.things.release(held)?.1.map(|thing| (held, thing)));
            }
        }
        if gone.is_empty() {
            return Ok(Step::Done(Answer::new(refs)));
        }
        Ok(Step::Ask(Wanting::Dispose(gone), Released { refs }))
    }

    fn resume(_: Endpoints<'_>, Released { refs }: Released, _: u32) -> Result<Step<Wanting, Released>, Halt> {
        Ok(Step::Done(Answer::new(refs)))
    }
}
