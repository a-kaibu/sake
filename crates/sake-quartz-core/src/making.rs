//! ホストに物を作らせる方法: ゲストの quartz.dll が音楽のために作るグラフと、IMediaEventEx::SetNotifyWindow の投函するスレッド。
//!
//! 規則は Windows 実機 (guest/graphevent.golden・graphmidi.golden)。

use kome::{ObjectId, ThreadId};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{ComObject, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::controls::{S_OK, View, graph};
use crate::events::{Effect, reschedule, sync};
use crate::graph::{Face, Graph, Lamp, Window};

#[cfg(test)]
mod tests;

/// ホストに頼むこと。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Make {
    /// フィルタグラフの IGraphBuilder の COM の区画を作る。
    Graph,
    /// ゲストのイベントと、それを終わりの時刻に立てるタイマを持つ。
    Attach(Handle),
    /// 終わりの時刻にメッセージを投函するスレッドと、それを起こす印を作る。
    Notifier,
    /// 状態を変えた後にホストがすること。
    Do(Effect),
}

/// 頼みで作ったもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// 何も作らない頼みが済んだ。
    Nothing,
    /// COM の区画の番地。
    Address(u32),
    /// 出来事のイベントとタイマ。
    Lamp(Lamp),
    /// 投函するスレッドと起こす印。
    Notifier(ThreadId, ObjectId),
}

impl Ask for Make {
    type Reply = Made;
}

/// 頼みが済んだ後の一手。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 作った区画を新しいグラフにする。`noticed` があれば、そのイベントを持たせる。
    Insert {
        /// 出来事を表すゲストのイベント。
        noticed: Option<Handle>,
    },
    /// 作ったイベントとタイマをグラフに持たせて、グラフを返す。
    Light(u32),
    /// 残りを頼む。
    Tell(Plan),
}

/// SetNotifyWindow の残り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// グラフのポインタ。
    pub this: u32,
    /// 残りの頼み (後ろから取り出す)。
    pub left: Vec<Make>,
    /// 出来事が残っていれば最後のエラーを 0 にするか。
    pub cleared: bool,
}

/// 一つの方法の、呼ばれた時の仕事。
pub trait Maker {
    /// 引数の組。
    type Args: sake_winapi::portable::PortableArgs;

    /// 初めの頼みを返す。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(view: View<'_>, args: Self::Args) -> Result<Step<Make, Then>, Halt>;
}

/// `M` の仕事を始め、頼みの答えを受けて進める関数。
pub struct Making<M>(core::marker::PhantomData<M>);

impl<M: Maker> Operation for Making<M> {
    type Args = M::Args;
    type State<'a> = View<'a>;
    type Ask = Make;
    type Next = Then;

    fn start(view: View<'_>, args: Self::Args) -> Result<Step<Make, Then>, Halt> {
        M::begin(view, args)
    }

    fn resume(view: View<'_>, then: Then, reply: Made) -> Result<Step<Make, Then>, Halt> {
        made(view, then, reply)
    }
}

/// `MusicGraph()`: 出来事のイベントを持たない (古い版の sake の quartz.dll が呼ぶ形) MIDI の音楽だけを鳴らすグラフ。
pub type MusicGraph = Making<Unlit>;

/// `MusicGraphOn(noticed)`: 出来事が列にある間、ゲストのイベント `noticed` を立てる音楽のグラフ。
pub type MusicGraphOn = Making<Lit>;

/// IMediaEventEx::SetNotifyWindow。
pub type SetNotifyWindow = Making<Notified>;

/// [`MusicGraph`] の仕事。
///
/// # 契約
/// - 後: 参照 1 の新しいグラフの IGraphBuilder @test(a_new_graph_is_kept) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub enum Unlit {}

/// [`MusicGraphOn`] の仕事。
///
/// # 契約
/// - 後: 参照 1 の新しいグラフの IGraphBuilder @test(a_new_graph_is_kept) @test(sake::guests graphevent::the_default_host_matches_windows)
pub enum Lit {}

impl Maker for Unlit {
    type Args = ();

    fn begin(_: View<'_>, (): ()) -> Result<Step<Make, Then>, Halt> {
        Ok(Step::Ask(Make::Graph, Then::Insert { noticed: None }))
    }
}

impl Maker for Lit {
    type Args = (Handle,);

    fn begin(_: View<'_>, (noticed,): (Handle,)) -> Result<Step<Make, Then>, Halt> {
        Ok(Step::Ask(Make::Graph, Then::Insert { noticed: Some(noticed) }))
    }
}

/// 作った区画を新しいグラフにし、続きを進める。
fn made(view: View<'_>, then: Then, reply: Made) -> Result<Step<Make, Then>, Halt> {
    match (then, reply) {
        (Then::Insert { noticed }, Made::Address(address)) => {
            view.graphs.insert(Face::Builder, address, Graph::default());
            Ok(match noticed {
                Some(noticed) => Step::Ask(Make::Attach(noticed), Then::Light(address)),
                None => Step::Done(Answer::new(address)),
            })
        }
        (Then::Light(address), Made::Lamp(lamp)) => {
            graph(view.graphs, ComObject(address))?.lamp = Some(lamp);
            Ok(Step::Done(Answer::new(address)))
        }
        (Then::Tell(plan), reply) => told(view, plan, reply),
        (Then::Insert { .. } | Then::Light(_), _) => Err(Halt::Broken(Broken::State("quartz の頼みと答えが違う"))),
    }
}

/// SetNotifyWindow の次の頼み。無ければ答える。
fn next(mut plan: Plan) -> Step<Make, Then> {
    if let Some(make) = plan.left.pop() {
        return Step::Ask(make, Then::Tell(plan));
    }
    Step::Done(if plan.cleared { Answer::fail(WinError::SUCCESS, S_OK) } else { Answer::new(S_OK) })
}

/// 投函するスレッドがある時の残り: 期限を取り直させ、出来事が残っていれば一つ投函する。
fn rescheduled(mut view: View<'_>, this: ComObject, mut effects: Vec<Effect>) -> Result<Plan, Halt> {
    reschedule(&mut view, this, &mut effects)?;
    let &mut Graph { song, window, .. } = graph(view.graphs, this)?;
    let queued = song.and_then(|(stream, _)| view.notices.get(&stream)).is_some_and(|queue| !queue.is_empty());
    if queued {
        effects.extend(window.map(Effect::Post));
    }
    let left = effects.into_iter().rev().map(Make::Do).collect();
    Ok(Plan { this: this.0, left, cleared: queued })
}

/// 投函するスレッドを作った後と、残りの頼みの後。
fn told(view: View<'_>, plan: Plan, reply: Made) -> Result<Step<Make, Then>, Halt> {
    match reply {
        Made::Nothing => Ok(next(plan)),
        Made::Notifier(thread, wake) => {
            view.services.insert(thread, (plan.this, wake));
            graph(view.graphs, ComObject(plan.this))?.service = Some((thread, wake));
            Ok(next(rescheduled(view, ComObject(plan.this), Vec::new())?))
        }
        Made::Address(_) | Made::Lamp(_) => Err(Halt::Broken(Broken::State("quartz の頼みと答えが違う"))),
    }
}

/// [`SetNotifyWindow`] の仕事。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `Halt` @test(the_window_is_told_of_queued_notices)
/// - 後: 宛先が NULL なら投函をやめ、他は覚えて、投函するスレッドが無ければ作り、並んだ出来事があれば一つ投函して最後のエラーを 0 にする。以後は並ぶたびに一つ投函する。S_OK @test(the_window_is_told_of_queued_notices) @test(sake::guests graphevent::the_default_host_matches_windows)
pub enum Notified {}

impl Maker for Notified {
    type Args = (ComObject, Number, Number, Number);

    fn begin(mut view: View<'_>, (this, hwnd, message, data): Self::Args) -> Result<Step<Make, Then>, Halt> {
        let mut effects = Vec::new();
        sync(&mut view, this, &mut effects)?;
        let window = (hwnd.0 != 0).then_some(Window { hwnd: hwnd.0, message: message.0, data: data.0 });
        let graph = graph(view.graphs, this)?;
        graph.window = window;
        let serviced = graph.service.is_some();
        if window.is_some() && serviced {
            return Ok(next(rescheduled(view, this, effects)?));
        }
        let mut left: Vec<Make> = window.map(|_| Make::Notifier).into_iter().collect();
        left.extend(effects.into_iter().rev().map(Make::Do));
        Ok(next(Plan { this: this.0, left, cleared: false }))
    }
}
