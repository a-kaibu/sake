//! IMediaControl の再生・一時停止・停止。規則は Windows 実機 (guest/graphmidi.golden、docs/measured/quartz.md)。
//!
//! 止まっていた所から始めると最後のエラーは 0 で S_FALSE (実機は用意を別のスレッドで進める)。一時停止からは最後のエラーを変えずに S_OK。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::QuartzCase;
use crate::controls::{S_OK, View, graph};
use crate::events::{Effect, emit, left_stop, reschedule, sync};
use crate::notices::EC_PAUSED;
use crate::playback::{FilterState, Playback};

#[cfg(test)]
mod tests;

/// S_FALSE (再生と一時停止を始めたが、まだ済んでいない)。
const S_FALSE: u32 = 1;

/// ホストにさせる残りと、その後の答え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Todo {
    /// 残り (後ろから取り出す)。
    pub left: Vec<Effect>,
    /// 答え。
    pub answer: Answer,
}

/// 次の頼み。無ければ答える。
fn next(mut todo: Todo) -> Step<Effect, Todo> {
    if let Some(effect) = todo.left.pop() {
        return Step::Ask(effect, todo);
    }
    Step::Done(todo.answer)
}

/// `effects` を順に頼んでから `answer`。
fn after(mut effects: Vec<Effect>, answer: Answer) -> Step<Effect, Todo> {
    effects.reverse();
    next(Todo { left: effects, answer })
}

/// 最後のエラーを 0 にする `value`。
const fn cleared(value: u32) -> Answer {
    Answer::fail(WinError::SUCCESS, value)
}

/// 状態 `before` から始めた時の答え。
const fn started(before: FilterState) -> Answer {
    match before {
        FilterState::Stopped => cleared(S_FALSE),
        FilterState::Paused | FilterState::Running => Answer::new(S_OK),
    }
}

/// 終わりの出来事を列に足してから、読み込んだ音楽の流れと再生。
fn loaded<'v>(view: &'v mut View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<(sake_host::SoundStream, &'v mut Playback), Halt> {
    sync(view, this, effects)?;
    let (stream, playback) = graph(view.graphs, this)?.song.as_mut().ok_or(Halt::Refused(QuartzCase::EmptyGraph.into()))?;
    Ok((*stream, playback))
}

/// 一つの方法の、呼ばれた時の仕事。
pub trait Method {
    /// 状態を変え、ホストにさせることを `effects` に積んで、答えを返す。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(view: View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<Answer, Halt>;
}

/// `M` の仕事をしてから、頼みを順に果たして答える関数。
pub struct Transport<M>(core::marker::PhantomData<M>);

impl<M: Method> Operation for Transport<M> {
    type Args = (ComObject,);
    type State<'a> = View<'a>;
    type Ask = Effect;
    type Next = Todo;

    fn start(view: View<'_>, (this,): Self::Args) -> Result<Step<Effect, Todo>, Halt> {
        let mut effects = Vec::new();
        let answer = M::begin(view, this, &mut effects)?;
        Ok(after(effects, answer))
    }

    fn resume(_: View<'_>, todo: Todo, _: u32) -> Result<Step<Effect, Todo>, Halt> {
        Ok(next(todo))
    }
}

/// IMediaControl::Run。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、音楽を読み込んでいないフィルタグラフは `Halt` @test(run_pause_and_stop_answer_as_measured)
/// - 後: 今から鳴り始め、ファイルと鳴らし始める所をホストへ渡す (終わりからなら渡さない)。再生中なら何も変えない @test(run_pause_and_stop_answer_as_measured) @test(sake::guests graphmidi::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
pub enum Running {}

impl Method for Running {
    fn begin(mut view: View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<Answer, Halt> {
        let at = view.now;
        let (stream, playback) = loaded(&mut view, this, effects)?;
        let (before, from) = playback.run(at);
        let sounding = playback.left(at).sounding;
        if let Some(from) = from
            && sounding
        {
            let file = view.songs.files.get(&stream).ok_or(Halt::Broken(sake_core::end::Broken::State("音楽の中身が無い")))?.clone();
            effects.push(Effect::Play { stream, at, from, file });
        }
        if before == FilterState::Stopped {
            left_stop(&mut view, this, effects)?;
        }
        reschedule(&mut view, this, effects)?;
        Ok(started(before))
    }
}

/// IMediaControl::Pause。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、音楽を読み込んでいないフィルタグラフは `Halt` @test(run_pause_and_stop_answer_as_measured)
/// - 後: 今の所で一時停止し、鳴っている途中ならホストの流れを閉じる @test(run_pause_and_stop_answer_as_measured) @test(sake::guests graphmidi::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
pub enum Pausing {}

impl Method for Pausing {
    fn begin(mut view: View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<Answer, Halt> {
        let now = view.now;
        let (stream, playback) = loaded(&mut view, this, effects)?;
        let before = playback.pause(now);
        if before.sounding {
            effects.push(Effect::Close(stream));
        }
        match before.state {
            FilterState::Stopped => left_stop(&mut view, this, effects)?,
            FilterState::Running => emit(&mut view, this, EC_PAUSED, effects)?,
            FilterState::Paused => {}
        }
        reschedule(&mut view, this, effects)?;
        Ok(started(before.state))
    }
}

/// IMediaControl::Stop。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタは `Halt` @test(run_pause_and_stop_answer_as_measured)
/// - 後: 止めて S_OK。鳴っている途中ならホストの流れを閉じる。再生中か一時停止中だったなら最後のエラーは 0、止まっていたか音楽を読み込んでいなければ変えない @test(run_pause_and_stop_answer_as_measured) @test(sake::guests graphmidi::the_default_host_matches_windows) @test(sake::quartz quartz::a_song_goes_to_the_host)
pub enum Stopping {}

impl Method for Stopping {
    fn begin(mut view: View<'_>, this: ComObject, effects: &mut Vec<Effect>) -> Result<Answer, Halt> {
        let now = view.now;
        sync(&mut view, this, effects)?;
        let Some((stream, playback)) = graph(view.graphs, this)?.song.as_mut() else { return Ok(Answer::new(S_OK)) };
        let (stream, before) = (*stream, playback.stop(now));
        if before.sounding {
            effects.push(Effect::Close(stream));
        }
        reschedule(&mut view, this, effects)?;
        Ok(match before.state {
            FilterState::Stopped => Answer::new(S_OK),
            FilterState::Paused | FilterState::Running => cleared(S_OK),
        })
    }
}
