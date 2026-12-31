//! 非同期のハンドルの通信を、プロセスに一つの裏のスレッドで進める ([`Jobs`])。
//!
//! Windows 実機で測った (docs/measured/wininet.md の「非同期の送受信」)。関数は通信を待つところで FALSE と ERROR_IO_PENDING を返し、残りを
//! 仕事にする。裏のスレッドは仕事を進め、知らせと INTERNET_STATUS_REQUEST_COMPLETE を呼ぶ。待っている操作のあるハンドルを閉じると、
//! ERROR_INTERNET_OPERATION_CANCELLED で終える。

use kome::{ObjectId, ThreadId};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::invoke::Invoke;
use sake_winapi::step::{Halt, Operation, Step};

use super::{NetAsk, OpenUrlA, Opening, QueryDataAvailable, ReadFile, Reading, SendRequestA, Sending, Sent, Waiting};
use crate::http::status::{Event, Notice};
use crate::http::{FALSE, case};
use crate::WininetCase;

/// ERROR_IO_PENDING。
pub(super) const PENDING: u32 = 997;
/// ERROR_INTERNET_OPERATION_CANCELLED。
const CANCELLED: u32 = 12017;

/// 通信を待っている操作の残り。
#[derive(Clone, Copy, Debug, Save)]
pub enum Work {
    /// HttpSendRequest。
    Send(Sent),
    /// InternetReadFile。
    Read(Reading),
    /// InternetQueryDataAvailable。
    Available(Waiting),
    /// InternetOpenUrl。
    Open(Opening),
}

/// ハンドル `handle` の仕事。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Job {
    pub(super) handle: u32,
    pub(super) work: Work,
    /// 完了を知らせるハンドルと呼び出し側の値。InternetOpenUrl は InternetOpen のハンドルに、他は自分のハンドルに知らせる。
    pub(super) report: (u32, u64),
}

/// 裏のスレッドと、起こす印。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Worker {
    /// スレッド。
    pub thread: ThreadId,
    /// 仕事を足したときと通信の表が変わったときに立つ印。
    pub wake: ObjectId,
}

/// 非同期の仕事と、裏のスレッドが呼ぶ知らせ。
#[derive(Debug, Default, Save)]
pub struct Jobs {
    pub(super) queue: Vec<Job>,
    pub(super) outbox: Vec<Notice>,
    /// 裏のスレッド。初めて仕事を作るときに作る。
    pub worker: Option<Worker>,
}

impl Jobs {
    /// ハンドル `handle` の仕事があるか。
    pub(super) fn busy(&self, handle: u32) -> bool {
        self.queue.iter().any(|job| job.handle == handle)
    }
}

/// 裏のスレッドの次の一手。
#[derive(Debug)]
pub enum Turn {
    /// 手続きを呼び、戻ったら続ける。
    Call(Invoke),
    /// 通信の表を変えたので、全てのスレッドを起こして続ける。
    Ring,
    /// 仕事を足すか通信の表が変わるか、期限 (ナノ秒) まで眠る。
    Sleep(Option<u64>),
}

/// 仕事の一回分の結果。
enum Advanced {
    Waiting(Work, Option<u64>),
    Changed(Work),
    Finished(u32, u32),
}

/// 答え `step` を仕事の結果にする。`more` は成功した答えの誤りの欄。
fn advanced<N>(step: Step<NetAsk, N>, work: fn(N) -> Work, more: u32) -> Advanced {
    match step {
        Step::Ask(NetAsk::Wait(deadline), next) => Advanced::Waiting(work(next), deadline),
        Step::Ask(NetAsk::Ring | NetAsk::Wake, next) => Advanced::Changed(work(next)),
        Step::Done(answer) => {
            let error = if answer.value == FALSE { answer.error.map(WinError::number).absent(Absent::Unset, 0) } else { more };
            Advanced::Finished(answer.value, error)
        }
    }
}

/// 仕事 `job` を進められるだけ一回進める。
fn advance(state: &mut Sending<'_>, job: Job) -> Result<Advanced, Halt> {
    Ok(match job.work {
        Work::Send(next) => advanced(SendRequestA::resume(state.reborrow(), next, ())?, Work::Send, 0),
        Work::Read(next) => advanced(ReadFile::resume(state.reborrow(), next, ())?, Work::Read, 0),
        Work::Available(next) => {
            let step = QueryDataAvailable::resume(state.reborrow(), next, ())?;
            let there = state.exchanges.flight(job.handle).map(|flight| flight.response.available());
            let there = sake_num::len32(there.absent(Absent::NotFound, 0)).ok_or_else(|| case(WininetCase::LongText))?;
            advanced(step, Work::Available, there)
        }
        Work::Open(next) => {
            let step = OpenUrlA::resume(state.reborrow(), next, ())?;
            advanced(step, Work::Open, 0)
        }
    })
}

/// 裏のスレッドの一回分。
///
/// # 契約
/// - 後: 溜めた知らせがあれば一つ呼ぶ。無ければ仕事を進め、表を変えたら鳴らす。何も進まなければ、一番早い期限まで眠る @test(a_queued_read_completes_with_its_notices)
pub fn turn(state: &mut Sending<'_>) -> Result<Turn, Halt> {
    loop {
        if !state.jobs.outbox.is_empty() {
            let notice = state.jobs.outbox.remove(0);
            return Ok(Turn::Call(notice.call(state.word)));
        }
        let mut deadline: Option<u64> = None;
        let mut index = 0;
        while let Some(&job) = state.jobs.queue.get(index) {
            let step = advance(state, job)?;
            let mut told = state.wire.handles.take_notices();
            state.jobs.outbox.append(&mut told);
            match step {
                Advanced::Waiting(work, until) => {
                    if let Some(queued) = state.jobs.queue.get_mut(index) {
                        queued.work = work;
                    }
                    deadline = match (deadline, until) {
                        (Some(left), Some(right)) => Some(left.min(right)),
                        (left, right) => left.or(right),
                    };
                    index = index.saturating_add(1);
                }
                Advanced::Changed(work) => {
                    if let Some(queued) = state.jobs.queue.get_mut(index) {
                        queued.work = work;
                    }
                    return Ok(Turn::Ring);
                }
                Advanced::Finished(result, error) => {
                    state.jobs.queue.remove(index);
                    let (handle, context) = job.report;
                    state.wire.handles.queue(handle, context, Event::Completed { result, error });
                    let mut told = state.wire.handles.take_notices();
                    state.jobs.outbox.append(&mut told);
                }
            }
        }
        if state.jobs.outbox.is_empty() {
            return Ok(Turn::Sleep(deadline));
        }
    }
}

/// ハンドル `gone` の仕事を取り消し、終わりの知らせを溜める。取り消したものがあれば `true`。閉じる前に呼ぶ。
pub(super) fn cancel(state: &mut Sending<'_>, gone: &[u32]) -> bool {
    let mut cancelled = false;
    for &handle in gone {
        while let Some(index) = state.jobs.queue.iter().position(|job| job.handle == handle) {
            let (told, context) = state.jobs.queue.remove(index).report;
            // 接続を閉じたことを知らせてから、完了を知らせる
            for event in state.exchanges.drop_flight(&mut state.line, handle) {
                state.wire.handles.tell(handle, event);
            }
            state.wire.handles.queue(told, context, Event::Completed { result: FALSE, error: CANCELLED });
            cancelled = true;
        }
    }
    cancelled
}
