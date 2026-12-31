//! 通信する関数の途中と終わりに、溜めた状態の知らせを呼ぶ。
//!
//! 関数は知らせを [`crate::http::Handles`] に溜め、`Told` の付く関数が止まるたびと終わりに、溜めた順に一つずつ手続きを呼んでから、関数の
//! 頼みか答えを出す。

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::invoke::Invoke;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::jobs::{Job, PENDING, Work};
use super::{CloseHandle, ConnectA, ConnectW, NetAsk, OpenRequestA, OpenRequestW, OpenUrlA, OpenUrlW, Opening, QueryDataAvailable, ReadFile, SendRequestA, Sending};
use crate::WininetCase;
use crate::http::status::{Event, Notice};
use crate::http::{FALSE, case};

/// 知らせを呼ぶ関数の頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// 通信の頼み。
    Net(NetAsk),
    /// 状態の知らせの手続きを呼ぶ。
    Tell(Invoke),
}

impl Ask for Request {
    type Reply = ();
}

/// 知らせを呼び終えた後にすること。
#[derive(Clone, Copy, Debug, Save)]
pub enum After<N> {
    /// 関数の答え。
    Answer(Answer),
    /// 通信の頼みと、関数の続き。
    Ask(NetAsk, N),
    /// 仕事にしたので、裏のスレッドを起こしてから答える。
    Queue(Answer),
}

/// 知らせを呼ぶ関数の続き。
#[derive(Clone, Debug, Save)]
pub enum Telling<N> {
    /// 関数の続き。
    Running(N),
    /// 残りの知らせ (後ろから呼ぶ) と、その後。
    Calling(Vec<Notice>, After<N>),
    /// 裏のスレッドを起こした後の答え。
    Queued(Answer),
}

/// 知らせ `rest` (後ろから呼ぶ) の次を呼ぶか、`after` を出す。
fn deliver<N>(word: Word, mut rest: Vec<Notice>, after: After<N>) -> Step<Request, Telling<N>> {
    match rest.pop() {
        Some(notice) => Step::Ask(Request::Tell(notice.call(word)), Telling::Calling(rest, after)),
        None => match after {
            After::Answer(answer) => Step::Done(answer),
            After::Ask(ask, next) => Step::Ask(Request::Net(ask), Telling::Running(next)),
            After::Queue(answer) => Step::Ask(Request::Net(NetAsk::Wake), Telling::Queued(answer)),
        },
    }
}

/// 関数の進んだ結果 `step` を、溜まった知らせを先に呼ぶ形にする。
fn told<N>(state: &mut Sending<'_>, step: Step<NetAsk, N>) -> Step<Request, Telling<N>> {
    let mut notices = state.wire.handles.take_notices();
    notices.reverse();
    let after = match step {
        Step::Done(answer) => After::Answer(answer),
        Step::Ask(ask, next) => After::Ask(ask, next),
    };
    deliver(state.word, notices, after)
}

/// 仕事にできる関数の進んだ結果 `step`。非同期のハンドルで通信を待つなら仕事にして、FALSE と ERROR_IO_PENDING を返す。`deferred` なら
/// 通信の表を変えただけでも仕事にし、ハンドルを作った知らせの他は裏のスレッドが呼ぶ (送る関数は呼んだスレッドで通信を進めない)。
fn queued<N: Copy>(state: &mut Sending<'_>, step: Step<NetAsk, N>, (work, deferred): (fn(N) -> Work, bool)) -> Step<Request, Telling<N>> {
    let waiting = match &step {
        Step::Ask(NetAsk::Wait(_), next) => Some(*next),
        Step::Ask(NetAsk::Ring, next) if deferred => Some(*next),
        Step::Ask(NetAsk::Ring | NetAsk::Wake, _) | Step::Done(_) => None,
    };
    let job = waiting.and_then(|next| {
        let work = work(next);
        handle_of(work).map(|handle| Job { handle, work, report: state.wire.handles.report_of(handle, matches!(work, Work::Open(_))) })
    });
    let Some(job) = job.filter(|job| state.wire.handles.asynchronous(job.handle)) else { return told(state, step) };
    let mut caller = Vec::new();
    for notice in state.wire.handles.take_notices() {
        // 送る関数の作った知らせは呼んだスレッドで、InternetOpenUrl のものは裏のスレッドで呼ぶ
        if !deferred || (matches!(notice.event(), Event::Created(_)) && !matches!(job.work, Work::Open(_))) {
            caller.push(notice);
        } else {
            state.jobs.outbox.push(notice);
        }
    }
    caller.reverse();
    state.jobs.queue.push(job);
    deliver(state.word, caller, After::Queue(Answer::fail(WinError::code::<PENDING>(), FALSE)))
}

/// 仕事 `work` の続きの持ち主のハンドル。失敗を返すだけの続きには無い。
const fn handle_of(work: Work) -> Option<u32> {
    match work {
        Work::Send(next) | Work::Open(Opening::Sending(next)) => Some(next.request),
        Work::Read(next) => Some(next.request),
        Work::Available(next) => Some(next.request),
        Work::Open(Opening::Failed(_)) => None,
    }
}

/// 関数を、状態の知らせを呼びながら進める関数にする。型の引数を持つ一つの実装にすると Flux が止まるので、関数ごとに作る。
macro_rules! telling {
    ($($(#[$doc:meta])* $name:ident = $inner:ty;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = <$inner as Operation>::Args;
            type State<'a> = Sending<'a>;
            type Ask = Request;
            type Next = Telling<<$inner as Operation>::Next>;

            /// # 契約
            /// - 後: 関数が溜めた知らせを順に呼んでから、関数の頼みか答えを出す @test(notices_are_called_before_the_answer)
            fn start(mut state: Sending<'_>, args: Self::Args) -> Result<Step<Request, Self::Next>, Halt> {
                let step = <$inner as Operation>::start(state.reborrow(), args)?;
                Ok(told(&mut state, step))
            }

            fn resume(mut state: Sending<'_>, next: Self::Next, (): ()) -> Result<Step<Request, Self::Next>, Halt> {
                match next {
                    Telling::Running(next) => {
                        let step = <$inner as Operation>::resume(state.reborrow(), next, ())?;
                        Ok(told(&mut state, step))
                    }
                    Telling::Calling(rest, after) => Ok(deliver(state.word, rest, after)),
                    Telling::Queued(answer) => Ok(Step::Done(answer)),
                }
            }
        }
    )*};
}

/// [`telling!`] の、通信を待つと仕事になる関数の形。
macro_rules! queueing {
    ($($(#[$doc:meta])* $name:ident = $inner:ty, $work:expr, $deferred:literal, $handle:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = <$inner as Operation>::Args;
            type State<'a> = Sending<'a>;
            type Ask = Request;
            type Next = Telling<<$inner as Operation>::Next>;

            /// # 契約
            /// - 拒む: 仕事を待っているハンドルの別の操作は `Refused`
            /// - 後: 非同期のハンドルで通信を待つなら仕事にして ERROR_IO_PENDING、他は [`telling!`] と同じ @test(a_queued_read_completes_with_its_notices)
            fn start(mut state: Sending<'_>, args: Self::Args) -> Result<Step<Request, Self::Next>, Halt> {
                let handle: fn(&Self::Args) -> Option<u32> = $handle;
                if handle(&args).is_some_and(|handle| state.jobs.busy(handle)) {
                    return Err(case(WininetCase::BusyHandle));
                }
                let step = <$inner as Operation>::start(state.reborrow(), args)?;
                Ok(queued(&mut state, step, ($work, $deferred)))
            }

            fn resume(mut state: Sending<'_>, next: Self::Next, (): ()) -> Result<Step<Request, Self::Next>, Halt> {
                match next {
                    Telling::Running(next) => {
                        let step = <$inner as Operation>::resume(state.reborrow(), next, ())?;
                        Ok(queued(&mut state, step, ($work, $deferred)))
                    }
                    Telling::Calling(rest, after) => Ok(deliver(state.word, rest, after)),
                    Telling::Queued(answer) => Ok(Step::Done(answer)),
                }
            }
        }
    )*};
}

queueing! {
    /// `HttpSendRequestA`。
    ToldSendRequestA = SendRequestA, Work::Send, true, |args| Some(args.0.0);
    /// `InternetOpenUrlA`。
    ToldOpenUrlA = OpenUrlA, Work::Open, true, |_| None;
    /// `InternetOpenUrlW`。
    ToldOpenUrlW = OpenUrlW, Work::Open, true, |_| None;
    /// `InternetReadFile`。
    ToldReadFile = ReadFile, Work::Read, false, |args| Some(args.0.0);
    /// `InternetQueryDataAvailable`。
    ToldQueryDataAvailable = QueryDataAvailable, Work::Available, false, |args| Some(args.0.0);
}

telling! {
    /// `InternetConnectA`。
    ToldConnectA = ConnectA;
    /// `InternetConnectW`。
    ToldConnectW = ConnectW;
    /// `HttpOpenRequestA`。
    ToldOpenRequestA = OpenRequestA;
    /// `HttpOpenRequestW`。
    ToldOpenRequestW = OpenRequestW;
    /// `InternetCloseHandle`。
    ToldCloseHandle = CloseHandle;
}
