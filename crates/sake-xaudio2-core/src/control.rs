//! 声とエンジンの状態を変える IXAudio2Voice と IXAudio2SourceVoice の方法。変更の後に、眠る鳴らすスレッドを起こし、止めたエンジンの
//! 掃き出しの知らせを呼ぶことを、呼ぶ側に頼む。

use core::marker::PhantomData;

use kome::{ObjectId, ThreadId};
use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::engine::{Caller, OperationSet, Time};
use crate::pass::Tell;
use crate::queries::VoiceCase;
use crate::state::{Instance, Service};
use crate::voice::{Voice, VoiceId};

pub mod effects;
pub mod engine;
pub mod mixing;
pub mod objects;
pub mod playing;
pub mod resting;
pub mod routing;
#[cfg(test)]
mod tests;

/// S_OK。
pub(crate) const S_OK: u32 = 0;
/// XAUDIO2_E_INVALID_CALL。
pub(crate) const REFUSED: u32 = 0x8896_0001;
/// 使えない操作の組 (XAUDIO2_COMMIT_ALL の外の、全ビット)。
pub const NO_SET: u32 = 0xFFFF_FFFF;

/// 操作の組の引数 (0 はすぐ)。
#[must_use]
pub const fn operation_set(set: u32) -> Option<OperationSet> {
    match core::num::NonZeroU32::new(set) {
        Some(set) => Some(OperationSet(set)),
        None => None,
    }
}

/// 声を変える方法の借りるもの。
pub struct Controlling<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// エンジンの番地ごとの IXAudio2。
    pub engines: &'a mut BTreeMap<u32, Instance>,
    /// IUnknown の番地から、そのエンジンの番地。
    pub unknowns: &'a mut BTreeMap<u32, u32>,
    /// 声の番地から、そのエンジンの番地。
    pub voices: &'a BTreeMap<u32, u32>,
    /// 鳴らすスレッドごとの控え。
    pub services: &'a BTreeMap<ThreadId, Service>,
    /// 今の時刻。
    pub now: Time,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 呼び出すゲストの手続き。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// 手続きの番地。
    pub target: u32,
    /// 引数の語。
    pub args: Vec<u32>,
}

/// 変更の後の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effects {
    /// 起こす鳴らすスレッドの印。
    pub wake: Option<ObjectId>,
    /// 呼ぶ手続き。
    pub call: Option<Call>,
}

impl Ask for Effects {
    type Reply = ();
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// この語を返す。
    Answer(u32),
    /// 止めたエンジンの声の掃き出しの、次の知らせ。
    Flushing {
        /// 声。
        voice: u32,
    },
}

/// 一つの方法の行うこと。
pub enum Outcome {
    /// この語を返す。
    Answer(u32),
    /// 状態を変えた。鳴らすスレッドを起こし、知らせがあれば呼ぶ。
    Changed {
        /// エンジンの番地。
        engine: u32,
        /// 声。
        voice: u32,
        /// 呼ぶ知らせ。
        tell: Option<Tell>,
        /// 返す語。
        answer: u32,
    },
    /// この手続きを呼んで S_OK を返す。
    Call(Call),
}

/// 一つの方法。
pub trait Request {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼ばれたときに行うこと。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn run(state: &mut Controlling<'_>, args: Self::Args) -> Result<Outcome, Halt>;
}

/// 声を変える方法。
pub struct Control<R>(PhantomData<R>);

impl<R: Request> Operation for Control<R> {
    type Args = R::Args;
    type State<'a> = Controlling<'a>;
    type Ask = Effects;
    type Next = Next;

    fn start(mut state: Controlling<'_>, args: R::Args) -> Result<Step<Effects, Next>, Halt> {
        let outcome = R::run(&mut state, args)?;
        finish(&mut state, outcome)
    }

    fn resume(mut state: Controlling<'_>, next: Next, (): ()) -> Result<Step<Effects, Next>, Halt> {
        match next {
            Next::Answer(answer) => Ok(Step::Done(Answer::new(answer))),
            Next::Flushing { voice } => {
                let Some(engine) = state.voices.get(&voice).copied() else { return Ok(Step::Done(Answer::new(S_OK))) };
                match instance_mut(&mut state, engine)?.engine.flush(VoiceId(voice)) {
                    Some(tell) => {
                        let call = notice(&mut state.guest, tell)?;
                        Ok(Step::Ask(Effects { wake: None, call: Some(call) }, Next::Flushing { voice }))
                    }
                    None => Ok(Step::Done(Answer::new(S_OK))),
                }
            }
        }
    }
}

/// 行うことを一手にする。
fn finish(state: &mut Controlling<'_>, outcome: Outcome) -> Result<Step<Effects, Next>, Halt> {
    Ok(match outcome {
        Outcome::Answer(answer) => Step::Done(Answer::new(answer)),
        Outcome::Changed { engine, voice, tell, answer } => {
            let wake = poke(state, engine)?;
            let next = match tell {
                Some(_) => Next::Flushing { voice },
                None => Next::Answer(answer),
            };
            let call = match tell {
                Some(tell) => Some(notice(&mut state.guest, tell)?),
                None => None,
            };
            if wake.is_none() && call.is_none() { Step::Done(Answer::new(answer)) } else { Step::Ask(Effects { wake, call }, next) }
        }
        Outcome::Call(call) => Step::Ask(Effects { wake: None, call: Some(call) }, Next::Answer(S_OK)),
    })
}

/// エンジン `engine`。
fn instance_mut<'a>(state: &'a mut Controlling<'_>, engine: u32) -> Result<&'a mut Instance, Halt> {
    state.engines.get_mut(&engine).ok_or(Halt::Broken(Broken::State("XAudio2 のエンジンが無い")))
}

/// 声 `this` のエンジンの番地と声。
pub(crate) fn found<'a>(engines: &'a BTreeMap<u32, Instance>, voices: &BTreeMap<u32, u32>, this: u32) -> Result<(u32, &'a Voice), Halt> {
    let engine = *voices.get(&this).ok_or(Halt::Refused(VoiceCase::NotVoice.into()))?;
    let instance = engines.get(&engine).ok_or(Halt::Broken(Broken::State("XAudio2 のエンジンが無い")))?;
    let voice = instance.engine.voice(VoiceId(this)).ok_or(Halt::Broken(Broken::State("XAudio2 の声が無い")))?;
    Ok((engine, voice))
}

/// 呼んだスレッドが、エンジン `engine` の鳴らすスレッド (知らせの中) か。
pub(crate) fn caller(state: &mut Controlling<'_>, engine: u32) -> Result<Caller, Halt> {
    let thread = state.thread;
    let inside = instance_mut(state, engine)?.service == Some(thread);
    Ok(if inside { Caller::Sound } else { Caller::Other })
}

/// 眠っている鳴らすスレッドに、することができていれば、起こす印。
fn poke(state: &mut Controlling<'_>, engine: u32) -> Result<Option<ObjectId>, Halt> {
    let now = state.now;
    let held = instance_mut(state, engine)?;
    if !held.engine.poke(now) {
        return Ok(None);
    }
    let thread = held.service.ok_or(Halt::Broken(Broken::State("眠るスレッドが無い")))?;
    let service = state.services.get(&thread).ok_or(Halt::Broken(Broken::State("眠るスレッドの控えが無い")))?;
    Ok(Some(service.wake))
}

/// 知らせの受け手の関数の呼び出し。関数の表は呼ぶたびに読む。
fn notice(guest: &mut Guest<'_>, Tell { listener, notice }: Tell) -> Result<Call, Halt> {
    let object = listener.0;
    let target = method(guest, object, notice.slot())?;
    Ok(Call { target, args: core::iter::once(object).chain(notice.value()).collect() })
}

/// `object` の仮想関数の表の `slot` 番目の関数。
pub(crate) fn method(guest: &mut Guest<'_>, object: u32, slot: u32) -> Result<u32, Halt> {
    let [table] = guest.words(Va::new(object))?;
    let [target] = guest.words(Va::new(table.wrapping_add(slot.wrapping_mul(4))))?;
    Ok(target)
}
