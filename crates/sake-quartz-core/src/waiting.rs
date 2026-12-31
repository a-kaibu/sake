//! 出来事と終わりを待つ方法: IMediaEvent の GetEvent と WaitForCompletion。規則は Windows 実機 (guest/graphevent.golden・
//! graphmidi.golden)。
//!
//! ホストにさせることを順に頼み終えてから、ゲストのメモリを書くか、時刻を決めるか、待つ。待ちが解けた後は [`woken`] が続ける。

use kome::{Instant, ObjectId};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{ComObject, Millis};
use sake_winapi::portable::PortableArgs;
use sake_winapi::guest::Va;
use sake_winapi::step::{Ask, Halt, Operation, Step};
use sake_winapi::wait::{Wait, Woken};

use crate::cases::QuartzCase;
use crate::controls::{S_OK, View, graph};
use crate::events::{Effect, completes, drain_to_completion, poll_completion, sync, take_notice};
use crate::notices::EC_COMPLETE;
use crate::playback::FilterState;

mod answering;
#[cfg(test)]
mod tests;

/// E_ABORT (期限までに出来事が無いか、終わらない)。
pub(crate) const E_ABORT: u32 = 0x8000_4004;
/// VFW_E_WRONG_STATE。
pub(crate) const VFW_E_WRONG_STATE: u32 = 0x8004_0227;
/// 終わりの待ちが列を覗く間隔 (10 ミリ秒)。これより長い待ちだけが覗く。
const PEEK: kome::Duration = kome::Duration::from_nanos(10_000_000);

/// GetEvent の引数の書き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Out {
    /// 出来事の番号。
    pub code: Va,
    /// 一つ目の値。
    pub first: Va,
    /// 二つ目の値。
    pub second: Va,
    /// 待ちの期限 (無限なら無し)。
    pub until: Option<Instant>,
}

/// 止めたスレッドの待っているもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// IMediaEvent::GetEvent の出来事。
    Event {
        /// 待っているフィルタグラフのポインタ。
        graph: u32,
        /// 引数の書き先と期限。
        out: Out,
    },
    /// IMediaEvent::WaitForCompletion の終わり。終わりの時刻か期限で解ける。
    Completion(Finishing),
}

/// 終わりの待ち。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Finishing {
    /// 待っているフィルタグラフのポインタ。
    pub graph: u32,
    /// 出来事の番号を書く先。
    pub code: Va,
    /// この時刻より後に解ければ、列に残るものの後始末をする (時計の終わりを越えるなら無し)。
    pub peeks: Option<Instant>,
}

/// ホストに頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    /// 状態を変えた後にホストがすること。
    Do(Effect),
    /// 今からのミリ秒の待ちの期限を決める。
    Until(u32),
    /// 呼んだスレッドを待たせる。
    Wait(Wait),
    /// 列を覗いた待ちの後始末をする。
    Peeked,
}

/// 頼みへの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// 何も返さない頼みが済んだ。
    Nothing,
    /// 決めた期限 (無限なら無し)。
    Until(Option<Instant>),
    /// 待ちが解けた。
    Woke(Woken),
}

impl Ask for Host {
    type Reply = Told;
}

/// ホストにさせることを終えた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Tail {
    /// ゲストのメモリに語を順に書いて答える。
    Answer {
        /// 書き先と語。
        writes: Vec<(Va, u32)>,
        /// 戻り値。
        value: u32,
    },
    /// GetEvent の期限を決めて止まる。
    GetEvent {
        /// 期限を決めるミリ秒。
        millis: u32,
        /// グラフのポインタ。
        this: u32,
        /// 引数の書き先。
        out: Out,
    },
    /// GetEvent が待つ。
    Listen {
        /// 出来事のイベント。
        object: ObjectId,
        /// グラフのポインタ。
        this: u32,
        /// 引数の書き先と期限。
        out: Out,
    },
    /// WaitForCompletion の期限を決める。
    Completion {
        /// 期限を決めるミリ秒。
        millis: u32,
        /// グラフのポインタ。
        this: u32,
        /// 出来事の番号を書く先。
        code: Va,
        /// 音楽の終わりの時刻。
        due: Instant,
    },
    /// 待ちの期限を聞いた後。
    Timed(Box<Tail>),
    /// 待ちが解けるのを聞いた後。
    Woken(Waiting),
    /// 後始末を頼んでから、終わりの待ちの答え。
    Peek(Finishing),
    /// 終わりの待ちの答え。
    Finish(Finishing),
}

/// 残りの頼みと、その後。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Script {
    /// 残りの頼み (後ろから取り出す)。
    pub left: Vec<Effect>,
    /// その後。
    pub tail: Tail,
}

/// 次の頼みか、`tail` の仕事。
fn run(view: View<'_>, mut script: Script) -> Result<Step<Host, Script>, Halt> {
    if let Some(effect) = script.left.pop() {
        return Ok(Step::Ask(Host::Do(effect), script));
    }
    answering::finish(view, script.tail)
}

/// `effects` を順に頼んでから `tail`。
fn after(view: View<'_>, mut effects: Vec<Effect>, tail: Tail) -> Result<Step<Host, Script>, Halt> {
    effects.reverse();
    run(view, Script { left: effects, tail })
}

/// 出来事の番号と、二つの 0 を書いて `value`。
fn told(out: Out, code: u32, value: u32) -> Tail {
    Tail::Answer { writes: vec![(out.code, code), (out.first, 0), (out.second, 0)], value }
}

/// 終わりの待ちの、出来事の番号 `event` を書く答え。
fn completed(code: Va, event: u32, value: u32) -> Tail {
    Tail::Answer { writes: vec![(code, event)], value }
}

/// 頼みが済んだ。
fn resumed(view: View<'_>, script: Script, reply: Told) -> Result<Step<Host, Script>, Halt> {
    let Script { left, tail } = script;
    match (tail, reply) {
        (Tail::Timed(tail), Told::Until(until)) => answering::timed(view, *tail, until),
        (Tail::Woken(waiting), Told::Woke(Woken::Signaled(_) | Woken::All | Woken::TimedOut)) => answering::woken(view, waiting),
        (Tail::Woken(_), Told::Woke(Woken::Refused)) => Err(Halt::Exhausted(kome::Resource::Objects)),
        (tail @ (Tail::Answer { .. } | Tail::GetEvent { .. } | Tail::Listen { .. } | Tail::Completion { .. } | Tail::Peek(_) | Tail::Finish(_)), Told::Nothing) => run(view, Script { left, tail }),
        (Tail::Timed(_) | Tail::Woken(_) | Tail::Answer { .. } | Tail::GetEvent { .. } | Tail::Listen { .. } | Tail::Completion { .. } | Tail::Peek(_) | Tail::Finish(_), _) => {
            Err(Halt::Broken(Broken::State("quartz の頼みと答えが違う")))
        }
    }
}

/// 待ちうる関数の始め方。
pub trait Method {
    /// 引数。
    type Args: PortableArgs;

    /// 頼みを並べる。
    ///
    /// # Errors
    ///
    /// 扱わないグラフの使い方。
    fn start(view: View<'_>, args: Self::Args) -> Result<Step<Host, Script>, Halt>;
}

/// 頼みを順に果たし、待てば解けた後を続ける関数。
pub struct Listening<M>(core::marker::PhantomData<M>);

impl<M: Method> Operation for Listening<M> {
    type Args = M::Args;
    type State<'a> = View<'a>;
    type Ask = Host;
    type Next = Script;

    fn start(view: View<'_>, args: M::Args) -> Result<Step<Host, Script>, Halt> {
        M::start(view, args)
    }

    fn resume(view: View<'_>, script: Script, reply: Told) -> Result<Step<Host, Script>, Halt> {
        resumed(view, script, reply)
    }
}

/// IMediaEvent::GetEvent。
pub type GetEvent = Listening<Getting>;
/// IMediaEvent::WaitForCompletion。
pub type WaitForCompletion = Listening<Completing>;

/// [`GetEvent`] の始め方。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `Halt` @test(an_event_is_taken_or_waited_for)
/// - 後: 一番古い出来事の番号を書き、値の二つに 0 を書いて S_OK。出来事が無く待たないか期限が来れば番号も 0 で E_ABORT。他は出来事か期限まで呼んだスレッドを止める @test(an_event_is_taken_or_waited_for) @test(sake::guests graphevent::the_default_host_matches_windows)
pub struct Getting;

impl Method for Getting {
    type Args = (ComObject, Va, Va, Va, Millis);

    fn start(mut view: View<'_>, (this, code, first, second, millis): Self::Args) -> Result<Step<Host, Script>, Halt> {
        let mut effects = Vec::new();
        sync(&mut view, this, &mut effects)?;
        let out = Out { code, first, second, until: None };
        let tail = match take_notice(&mut view, this, &mut effects)? {
            Some(notice) => told(out, notice, S_OK),
            None if millis.0 == 0 => told(out, 0, E_ABORT),
            None => Tail::GetEvent { millis: millis.0, this: this.0, out },
        };
        after(view, effects, tail)
    }
}

/// [`WaitForCompletion`] の始め方。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、通知を止めたグラフは `Halt` @test(completion_is_reported_or_waited_for)
/// - 後: 出来事の番号に 0 を書き (NULL でも確かめず、書けなければ access violation)、再生中でないか終わりの知らせを受け取り済みなら VFW_E_WRONG_STATE、終わっていれば EC_COMPLETE を書いて S_OK (知らせは一度の再生に一度)。他は終わりか期限まで呼んだスレッドを止める。待たなければ最後のエラーは変えない @test(completion_is_reported_or_waited_for) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub struct Completing;

impl Method for Completing {
    type Args = (ComObject, Millis, Va);

    fn start(mut view: View<'_>, (this, millis, code): Self::Args) -> Result<Step<Host, Script>, Halt> {
        let mut effects = Vec::new();
        sync(&mut view, this, &mut effects)?;
        let &mut crate::graph::Graph { flags, song, .. } = graph(view.graphs, this)?;
        if flags != 0 {
            return Err(Halt::Refused(QuartzCase::WaitWithoutNotices.into()));
        }
        let running = song.map(|(_, playback)| playback).filter(|playback| playback.state() == FilterState::Running);
        let Some(playback) = running else { return after(view, effects, completed(code, 0, VFW_E_WRONG_STATE)) };
        if !completes(&mut view, this)? && playback.due().is_none() {
            return after(view, effects, completed(code, 0, VFW_E_WRONG_STATE));
        }
        // 0 ミリ秒の待ちは一つだけ取り出し、待てる呼び出しは終わりの知らせまで全て捨てる。
        let found = if millis.0 == 0 { poll_completion(&mut view, this, &mut effects)? } else { drain_to_completion(&mut view, this, &mut effects)? };
        let tail = if found {
            completed(code, EC_COMPLETE, S_OK)
        } else if millis.0 == 0 {
            completed(code, 0, E_ABORT)
        } else if let Some(due) = playback.due() {
            Tail::Completion { millis: millis.0, this: this.0, code, due }
        } else {
            completed(code, 0, VFW_E_WRONG_STATE)
        };
        after(view, effects, tail)
    }
}
