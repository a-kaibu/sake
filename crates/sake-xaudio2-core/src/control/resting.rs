//! 拍の終わりを待ってから行う方法: IXAudio2::StopEngine と UnregisterForCallbacks。知らせの中では、何もせず S_OK。

use core::marker::PhantomData;

use kome::{Deadline, ObjectId, WaitMode};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::wait::{Signals, Wait, Woken};

use super::engine::owner;
use super::{Controlling, S_OK, caller, instance_mut};
use crate::args::{EngineRef, ListenerRef};
use crate::engine::Caller;
use crate::voice::Listener;

/// 拍の終わりの待ちの頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rest {
    /// 先に下ろす、拍の終わりの印 (初めに待つスレッドだけ)。
    pub lower: Option<ObjectId>,
    /// 待ち。
    pub wait: Wait,
}

impl Ask for Rest {
    type Reply = Woken;
}

/// 拍の終わりの後に行うこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// エンジンを止める。
    Stop {
        /// エンジン。
        engine: u32,
    },
    /// 受け手を消す。
    Unregister {
        /// エンジン。
        engine: u32,
        /// 受け手。
        listener: u32,
    },
}

/// 拍の終わりを待つ方法。
pub trait Pausing {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼んだ IXAudio2 と、待った後に行うこと。
    fn asked(args: Self::Args) -> (u32, fn(u32, u32) -> Then, u32);
}

/// 拍の終わりを待つ方法。
pub struct Resting<P>(PhantomData<P>);

impl<P: Pausing> Operation for Resting<P> {
    type Args = P::Args;
    type State<'a> = Controlling<'a>;
    type Ask = Rest;
    type Next = Then;

    fn start(mut state: Controlling<'_>, args: P::Args) -> Result<Step<Rest, Then>, Halt> {
        let (this, then, value) = P::asked(args);
        let engine = owner(state.engines, state.unknowns, this).map_err(|case| Halt::Refused(case.into()))?;
        if caller(&mut state, engine)? == Caller::Sound {
            return Ok(Step::Done(Answer::new(S_OK)));
        }
        let then = then(engine, value);
        match rest(&mut state, engine)? {
            Some(rest) => Ok(Step::Ask(rest, then)),
            None => done(&mut state, then),
        }
    }

    fn resume(mut state: Controlling<'_>, then: Then, _: Woken) -> Result<Step<Rest, Then>, Halt> {
        done(&mut state, then)
    }
}

/// 行っている拍があれば、その終わりの待ち。
pub(crate) fn rest(state: &mut Controlling<'_>, engine: u32) -> Result<Option<Rest>, Halt> {
    let services = state.services;
    let held = instance_mut(state, engine)?;
    if !held.engine.passing() {
        return Ok(None);
    }
    let thread = held.service.ok_or(Halt::Broken(Broken::State("拍を行うスレッドが無い")))?;
    let rested = services.get(&thread).ok_or(Halt::Broken(Broken::State("拍を行うスレッドの控えが無い")))?.rested;
    let first = !held.awaited;
    held.awaited = true;
    let wait = Wait { signals: Signals::One(rested), mode: WaitMode::Any, deadline: Deadline::Never, alertable: false };
    Ok(Some(Rest { lower: first.then_some(rested), wait }))
}

/// 待った後のことを行う。
fn done(state: &mut Controlling<'_>, then: Then) -> Result<Step<Rest, Then>, Halt> {
    let now = state.now;
    match then {
        Then::Stop { engine } => instance_mut(state, engine)?.engine.stop(now),
        Then::Unregister { engine, listener } => instance_mut(state, engine)?.engine.unregister(Listener(listener)),
    }
    Ok(Step::Done(Answer::new(S_OK)))
}

/// IXAudio2::StopEngine。
pub struct StopEngine;

impl Pausing for StopEngine {
    type Args = (EngineRef,);

    fn asked((EngineRef(this),): Self::Args) -> (u32, fn(u32, u32) -> Then, u32) {
        (this, |engine, _| Then::Stop { engine }, 0)
    }
}

/// IXAudio2::UnregisterForCallbacks。
pub struct Unregister;

impl Pausing for Unregister {
    type Args = (EngineRef, ListenerRef);

    fn asked((EngineRef(this), ListenerRef(listener)): Self::Args) -> (u32, fn(u32, u32) -> Then, u32) {
        (this, |engine, listener| Then::Unregister { engine, listener }, listener)
    }
}
