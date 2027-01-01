//! 声とエンジンを作って片付ける方法: 声の作成、SetEffectChain、DestroyVoice、最後の Release。効果の列を組み外しする間の、ゲストの
//! 呼び出し、拍の終わりの待ち、区画とヒープと印の扱いは、呼ぶ側に頼む。

use core::marker::PhantomData;

use kome::{ObjectId, ThreadId};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::Invoke;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::wait::Woken;

use crate::building::{Build, Listed};
use crate::control::Controlling;
use crate::control::resting::Rest;
use crate::engine::Time;
use crate::state::{Instance, Xaudio2};
use crate::voice::Voice;

mod chain;
mod engine;
#[cfg(test)]
mod tests;
mod voices;

pub use engine::Release;
pub use voices::{CreateMastering, CreateMasteringLegacy, CreateSource, CreateSubmix, DestroyVoice, SetEffectChain};

sake_core::cases! {
    /// 声とエンジンを片付ける、または効果の列を組む時の、扱わない使い方。
    LifeCase {
        LegacyEffect = "2.7 の効果",
        EffectAnswer = "Windows で順を測っていない効果の答え方",
        LastReleaseInCallback = "知らせの中での最後の Release",
    }
}

/// 方法の借りるもの。
pub struct Living<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// プロセスの全てのエンジン。
    pub audio: &'a mut Xaudio2,
    /// 今の時刻。
    pub now: Time,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

impl Living<'_> {
    /// 状態を変える方法の借り方。
    pub fn controlling(&mut self) -> Controlling<'_> {
        Controlling { guest: self.guest.reborrow(), engines: &mut self.audio.engines, unknowns: &mut self.audio.unknowns, voices: &self.audio.voices, services: &self.audio.services, now: self.now, thread: self.thread }
    }

    /// エンジン `engine`。
    fn instance(&mut self, engine: u32) -> Result<&mut Instance, Halt> {
        self.audio.instance_mut(engine).ok_or(Halt::Broken(Broken::State("XAudio2 のエンジンが無い")))
    }
}

/// 作る区画の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// ソース声。
    Source,
    /// 混ぜる声。
    Submix,
    /// 主の声。
    Master,
}

/// その場で済む、返事の無い頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// COM の区画を空ける。
    Free(u32),
    /// 取った作業場を返す。
    Return(u32),
    /// 効果の登録の情報を、ヒープのブロックとして返す。
    Properties(u32),
    /// 印を立てる。
    Raise(ObjectId),
    /// 時計の割り込みの間隔を細かくする。
    Sharpen,
    /// 時計の割り込みの間隔の要求を下げる。
    Relax,
    /// 声の開いた音の流れを閉じる。
    Close(u32),
}

/// 呼ぶ側への頼み。
#[derive(Clone, Debug)]
pub enum Want {
    /// 行っている拍の終わりを待つ。
    Rest(Rest),
    /// 効果を呼ぶための、0 で埋めた作業場を取る。
    Scratch(u32),
    /// ゲストの関数を呼ぶ。
    Invoke(Invoke),
    /// 声の区画を作る。
    Make {
        /// 声の種類。
        face: Face,
        /// 2.7 のエンジンか。
        legacy: bool,
    },
    /// エンジンを鳴らすスレッドを作る。先に `before` を行う。
    Start {
        /// 先に行うこと。
        before: Vec<Deed>,
        /// エンジン。
        engine: u32,
    },
    /// 順に行う。
    Deeds(Vec<Deed>),
}

/// [`Want`] の返事。
#[derive(Clone, Copy, Debug)]
pub enum Got {
    /// 待ちが解けた。
    Woken(Woken),
    /// 取った作業場 (取れなければ `None`)。
    Scratch(Option<u32>),
    /// ゲストの関数の戻り値。
    Returned(u32),
    /// 作った区画の番地。
    Made(u32),
    /// 作ったスレッドと、起こす印と、拍の終わりの印。
    Started {
        /// スレッド。
        thread: ThreadId,
        /// 起こす印。
        wake: ObjectId,
        /// 拍の終わりの印。
        rested: ObjectId,
    },
    /// 済んだ。
    Done,
}

impl Ask for Want {
    type Reply = Got;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// この語を返す。
    Answer(u32),
    /// 最後の Release を続ける。
    Release {
        /// エンジン。
        engine: u32,
    },
    /// 声を壊すのを続ける。
    Destroy {
        /// エンジン。
        engine: u32,
        /// 声。
        voice: u32,
    },
    /// 効果の列の作業場を取った。
    Scratch(Box<Build>),
    /// 次の呼び出しへ進む。
    Advance(Box<Build>),
    /// 効果の呼び出しが戻る。
    Called(Box<Build>),
    /// 効果の無い声の区画を作った。
    Made {
        /// エンジン。
        engine: u32,
        /// 出力先。
        out: u32,
        /// 作る声。
        voice: Box<Voice>,
    },
    /// 効果のある声の区画を作った。
    Chained {
        /// エンジン。
        engine: u32,
        /// 出力先。
        out: u32,
        /// 作る声。
        voice: Box<Voice>,
        /// 効果の列。
        listed: Listed,
    },
    /// 主の声の鳴らすスレッドを作った。
    Started {
        /// エンジン。
        engine: u32,
    },
}

/// 一手。
type Stepped = Result<Step<Want, Next>, Halt>;

/// 方法の始まり。
pub trait Begin {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼ばれたときに行うこと。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(living: &mut Living<'_>, args: Self::Args) -> Result<Step<Want, Next>, Halt>;
}

/// 声とエンジンを作って片付ける方法。
pub struct Life<B>(PhantomData<B>);

impl<B: Begin> Operation for Life<B> {
    type Args = B::Args;
    type State<'a> = Living<'a>;
    type Ask = Want;
    type Next = Next;

    fn start(mut living: Living<'_>, args: B::Args) -> Stepped {
        B::begin(&mut living, args)
    }

    fn resume(mut living: Living<'_>, next: Next, got: Got) -> Stepped {
        resumed(&mut living, next, got)
    }
}

/// 頼まずに返す。
const fn answer(value: u32) -> Step<Want, Next> {
    Step::Done(Answer::new(value))
}

/// `deeds` を行ってから `answer` を返す。
fn end(deeds: Vec<Deed>, answer: u32) -> Stepped {
    Ok(if deeds.is_empty() { Step::Done(Answer::new(answer)) } else { Step::Ask(Want::Deeds(deeds), Next::Answer(answer)) })
}

/// 頼みの返事 `got` を受けて、`next` を続ける。
fn resumed(living: &mut Living<'_>, next: Next, got: Got) -> Stepped {
    match (next, got) {
        (Next::Answer(answer), _) => Ok(Step::Done(Answer::new(answer))),
        (Next::Release { engine }, _) => engine::drop_engine(living, engine),
        (Next::Destroy { engine, voice }, _) => voices::destroy(living, engine, voice),
        (Next::Scratch(build), Got::Scratch(block)) => chain::prepared(living, build, block),
        (Next::Advance(build), _) => chain::advance(living, build),
        (Next::Called(build), Got::Returned(result)) => chain::returned(living, build, result),
        (Next::Made { engine, out, voice }, Got::Made(made)) => voices::made(living, (engine, made), out, *voice),
        (Next::Chained { engine, out, voice, listed }, Got::Made(made)) => voices::chained(living, (engine, made), out, voice, listed),
        (Next::Started { engine }, Got::Started { thread, wake, rested }) => voices::started(living, engine, thread, wake, rested),
        _ => Err(Halt::Broken(Broken::State("XAudio2 の頼みと違う返事"))),
    }
}
