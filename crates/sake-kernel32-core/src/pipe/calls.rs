//! パイプの端への呼び出し: 端を引き、仕事を頼み、すぐ済めば答え、済まなければ呼んだスレッドを待たせる。
//! 非同期の端の OVERLAPPED の要求は待たせない (Windows 実機 guest/pipe.golden・guest/npasync.golden)。

pub mod ops;
#[cfg(test)]
pub(crate) mod tests;
pub mod transfer;

use kome::{Deadline, ObjectId, ProcessId, ThreadId, WaitMode};
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::wait::{Signals, Wait, Woken};

use crate::cases::Kernel32Case;
use crate::error::WinError;
use crate::handles::Object;
use crate::notice::{self, Sheet};
use crate::status::Status;
use crate::sync::EndKey;
use crate::word::{FALSE, TRUE};

use super::answer::{Answering, answer};
use super::flow::{self, World};
use super::link::{Done, Work};
use super::table::Asking;
use super::table::types::{After, Asker, Later, Notice, Outs};

/// パイプの関数の触る所。
pub trait Calls<N: PartialEq + Clone>: Answering + World<N> {
    /// 呼んだスレッドと、そのプロセス。
    fn caller(&self) -> (ThreadId, ProcessId);

    /// 呼んだスレッドの起こす合図 (無ければ作る)。
    ///
    /// # Errors
    ///
    /// 作れなければ [`Halt`]。
    fn wake_signal(&mut self) -> Result<ObjectId, Halt>;

    /// `at` から `len` バイトに書けるかを確かめる。
    ///
    /// # Errors
    ///
    /// 書けなければ [`Halt::Fault`]。
    fn writable(&mut self, at: Va, len: usize) -> Result<(), Halt>;

    /// `at` から `len` バイトを読む。
    ///
    /// # Errors
    ///
    /// 読めなければ [`Halt::Fault`]、置き場が足りなければ上限。
    fn bytes(&mut self, at: Va, len: usize) -> Result<Vec<u8>, Halt>;
}

/// 待ちの解けた後に続けること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Waiting {
    /// 答えを書く所。
    pub outs: Outs,
    /// 済んだ知らせを書く所。
    pub notice: Option<Notice>,
}

/// パイプの関数の進み方。
pub type Stepped = Result<Step<Wait, Waiting>, Halt>;

/// 答えを一手にする。
const fn done(answer: Result<Answer, Halt>) -> Stepped {
    match answer {
        Ok(answer) => Ok(Step::Done(answer)),
        Err(halt) => Err(halt),
    }
}

/// 失敗の答え。
const fn refused(error: WinError) -> Stepped {
    Ok(Step::Done(Answer::fail(error, FALSE)))
}

/// ハンドル `handle` の指すパイプの端。
///
/// # Errors
///
/// コンソール・レジストリのキー・ソケットのハンドルは [`Halt::Refused`]。
///
/// # 契約
/// - 後: パイプの端。ファイルと NUL は `other`、他のハンドルと無いハンドルは ERROR_INVALID_HANDLE @test(a_handle_names_a_pipe_end_or_an_error)
pub fn end_of<S: Sheet + ?Sized>(state: &S, handle: u32, other: WinError) -> Result<Result<EndKey, WinError>, Halt> {
    let case = |case: Kernel32Case| Err(Halt::Refused(case.into()));
    match state.object(handle) {
        Some(Object::Pipe(end)) => Ok(Ok(end)),
        Some(Object::ConsoleOutput(_)) => case(Kernel32Case::ConsoleHandle),
        Some(Object::Key(..) | Object::Desktop | Object::Station) => case(Kernel32Case::RegistryKeyHandle),
        Some(Object::Socket(_)) => case(Kernel32Case::SocketHandle),
        Some(Object::File(_) | Object::Directory(_) | Object::Null) => Ok(Err(other)),
        Some(Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Shared(_)) | None => Ok(Err(WinError::INVALID_HANDLE)),
    }
}

/// 端 `end` に OVERLAPPED の要求を出した: 非同期の端の合図は下りる。
///
/// # Errors
///
/// 合図を送れなければ [`Halt`]。
///
/// # 契約
/// - 後: 非同期の名前のパイプの端の合図はシグナルでない @test(an_overlapped_request_does_not_block)
pub fn issued<N: PartialEq + Clone, S: Calls<N> + ?Sized>(state: &mut S, end: EndKey) -> Result<(), Halt> {
    match state.pipes().lamp(end).filter(|lamp| lamp.overlapped) {
        Some(lamp) => flow::light(state, lamp, 0),
        None => Ok(()),
    }
}

/// パイプの端に呼び出しを頼み、すぐ済めば答え、済まなければ待たせる。非同期の端の OVERLAPPED の要求は待たせない。
///
/// # Errors
///
/// 待ちを始められないか、知らせられなければ [`Halt`]。
///
/// # 契約
/// - 後: 済めば答え。済まなければ、非同期の要求は覚えて ERROR_IO_PENDING、他は起こす合図を待たせる @test(an_overlapped_request_does_not_block) @test(a_blocked_read_is_resumed_with_its_answer)
pub fn start<N: PartialEq + Clone, S: Calls<N> + ?Sized>(state: &mut S, end: EndKey, work: Work, outs: Outs, notice: Option<Notice>) -> Stepped {
    let (thread, process) = state.caller();
    let width = Sheet::width(state);
    let lamp = state.pipes().lamp(end);
    let request = lamp.filter(|lamp| lamp.overlapped).zip(notice);
    let after = lamp.filter(|_| request.is_none()).map(|lamp| After::of(lamp, &work));
    if request.is_some() {
        issued(state, end)?;
    }
    let (key, ticket) = match state.pipes().ask(end, Asker { thread, process, signal: None, after, later: None }, work) {
        Asking::Asked(key, ticket) => (key, ticket),
        Asking::Cut(cut) => {
            if let Some(after) = after {
                flow::apply(state, after, &cut)?;
            }
            return done(answer(state, cut, outs, None));
        }
    };
    flow::advance(state, key, (process, Some(thread)))?;
    let request = request.map(|(lamp, notice)| {
        let (buffer, count) = match outs {
            Outs::Read { buffer, count } => (buffer, count),
            Outs::Write { count } => (Va::new(0), count),
            Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. } => (Va::new(0), Va::new(0)),
        };
        let (bound, quiet) = state.pipes().noticed(end);
        (Later { end, link: key, notice, buffer, lamp, width, port: bound.filter(|_| !notice.silent), quiet }, count)
    });
    if let Some(finished) = state.pipes().done.remove(&thread) {
        // すぐに断られた呼び出しは OVERLAPPED に結果を書かない。
        if matches!(finished, Done::Refused(_)) {
            return done(answer(state, finished, outs, None));
        }
        return done(match request {
            Some((request, count)) => at_once(state, &request, count, finished),
            None => answer(state, finished, outs, notice),
        });
    }
    if let Some(notice) = notice {
        notice::kept(state, notice)?;
    }
    let lost = Halt::Broken(Broken::State("待つ呼び出しの頼み手が無い"));
    if let Some((request, _)) = request {
        state.pipes().askers.get_mut(&ticket).ok_or(lost)?.later = Some(request);
        return refused(WinError::IO_PENDING);
    }
    let signal = state.wake_signal()?;
    state.pipes().askers.get_mut(&ticket).ok_or(lost)?.signal = Some(signal);
    let wait = Wait { signals: Signals::One(signal), mode: WaitMode::Any, deadline: Deadline::Never, alertable: false };
    Ok(Step::Ask(wait, Waiting { outs, notice }))
}

/// パイプの待ちが解けた。
///
/// # Errors
///
/// 合図の他で解けたか、答えが無ければ内部の不変条件の違反。
///
/// # 契約
/// - 後: 覚えてある答えの [`answer`] の返事。保持したイベントは放す @test(a_blocked_read_is_resumed_with_its_answer)
pub fn resume<N: PartialEq + Clone, S: Calls<N> + ?Sized>(state: &mut S, Waiting { outs, notice }: Waiting, woken: Woken) -> Stepped {
    if !matches!(woken, Woken::Signaled(_)) {
        return Err(Halt::Broken(Broken::State("パイプの待ちが合図の他で解けた")));
    }
    let (thread, _) = state.caller();
    let finished = state.pipes().done.remove(&thread).ok_or(Halt::Broken(Broken::State("起こしたスレッドのパイプの答えが無い")))?;
    let reply = answer(state, finished, outs, notice)?;
    if let Some(notice) = notice {
        notice::left(state, notice)?;
    }
    Ok(Step::Done(reply))
}

/// 受け付けてすぐ済んだ要求の、呼び出しの返事。`count` は転送量を書く所 (0 なら書かない)。
///
/// # Errors
///
/// 知らせるか書けなければ [`Halt`]。
///
/// # 契約
/// - 後: 成功は転送量を書いて TRUE (消していなければポートにも知らせる)。読み残しは ERROR_MORE_DATA、ポートに結んだ端の読み残しと受け付けた後の失敗は知らせて ERROR_IO_PENDING で FALSE (転送量は書かない) @test(an_overlapped_request_does_not_block)
pub fn at_once<N: PartialEq + Clone, S: Calls<N> + ?Sized>(state: &mut S, later: &Later, count: Va, finished: Done) -> Result<Answer, Halt> {
    let failed = matches!(finished, Done::Failed(_));
    let (_, process) = state.caller();
    let (bytes, status) = flow::deliver(state, process, later, finished)?;
    let pending = failed || (status == Status::MoreData && later.port.is_some());
    if pending || status != Status::Success || !later.quiet.port {
        flow::report(state, (process, process), later, (bytes, status))?;
    }
    if pending {
        return Ok(Answer::fail(WinError::IO_PENDING, FALSE));
    }
    if status == Status::MoreData {
        return Ok(Answer::fail(WinError::MORE_DATA, FALSE));
    }
    if count != Va::new(0) {
        Sheet::write(state, count, &bytes.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}
