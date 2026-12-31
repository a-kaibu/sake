//! 記憶域とコンソールへの要求: ホストへ出し、終端を受け取り、kome とゲストへ伝える。

use sake_kernel32_core::counts::Tally;
use crate::win::leaf::Leaves;
use kome::{Completion, CompletionKind, Error, IoId, IoOutcome, IoSettled, Refusal};
use sake_num::{Absent, Clamped, OrAbsent as _};

use super::flight::InFlight;
use super::{Executor, Runtime};
use crate::end::{Broken, End};
use crate::guest::len64;
use crate::host::{Finished, Host, Ticket, UNREAD, Written};
use crate::win::{Outgoing, Windows};
use sake_meter::{Frame, KomeOp};

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// 要求の中身をホストへ渡す。コンソールへの出力は、その場で終える。
    pub(super) fn submit(&mut self, win: &mut Windows, io: IoId) -> Result<(), End> {
        let outgoing = self.state.outgoing.remove(&io).ok_or(End::Broken(Broken::State("中身の無い要求")))?;
        match outgoing {
            Outgoing::Storage(transfer) => {
                let now = self.host.now();
                self.host.submit(Ticket { io, part: 0 }, transfer.clone(), now);
                self.state.in_flight.insert(io, InFlight { transfer, part: 0, done: 0, data: Vec::new(), cancel: false });
                Ok(())
            }
            Outgoing::Console { stream, data } => {
                let outcome = match self.host.write(stream, &data).map_err(End::Host)? {
                    Written::All => IoOutcome::Done { transferred: len64(data.len()) },
                    Written::Unread => IoOutcome::Failed { error: UNREAD, transferred: 0 },
                };
                self.settle(win, io, outcome, &[])
            }
        }
    }

    /// ホストから終端した要求を受け取る。
    pub(super) fn collect(&mut self, win: &mut Windows) -> Result<(), End> {
        // kome が期限を処理し終えた時刻までに終えたものだけ (Runtime::inputs と同じ時刻で揃える)。
        let now = self.kernel.now();
        while let Some(finished) = self.host.poll(now) {
            self.finished(win, finished)?;
        }
        Ok(())
    }

    /// 転送が一つ終わった。要求の全体が終わったら終端させ、短ければ続きを出す。
    fn finished(&mut self, win: &mut Windows, finished: Finished) -> Result<(), End> {
        let Finished { ticket, outcome, data } = finished;
        // 終端させた後の通知、前の転送の通知は、ホストの重複として捨てる。
        let Some(entry) = self.state.in_flight.get_mut(&ticket.io).filter(|entry| entry.part == ticket.part) else { return Ok(()) };
        // 終わりの転送が運んだ内容。一度の転送で済むなら、集め直さずにそのまま渡す。
        let mut last: &[u8] = &[];
        let total = match outcome {
            IoOutcome::Done { transferred } => {
                let bytes = data.get(..usize::clamped(transferred)).absent(Absent::PastEnd, &data);
                entry.done = Tally { sum: entry.done, more: transferred }.total().min(entry.total());
                if transferred > 0 && entry.done < entry.total() && !entry.cancel {
                    entry.data.extend_from_slice(bytes);
                    let rest = entry.rest().ok_or(End::Broken(Broken::State("続きの転送を作れない")))?;
                    entry.part = entry.part.saturating_add(1);
                    let next = Ticket { io: ticket.io, part: entry.part };
                    let now = self.host.now();
                    self.host.submit(next, rest, now);
                    return Ok(());
                }
                last = bytes;
                IoOutcome::Done { transferred: entry.done }
            }
            IoOutcome::Failed { error, transferred } => IoOutcome::Failed { error, transferred: Tally { sum: entry.done, more: transferred }.total() },
            IoOutcome::Cancelled { transferred } => IoOutcome::Cancelled { transferred: Tally { sum: entry.done, more: transferred }.total() },
        };
        let entry = self.state.in_flight.remove(&ticket.io).ok_or(End::Broken(Broken::State("転送の記録が消えた")))?;
        let mut collected = entry.data;
        let whole = if collected.is_empty() {
            last
        } else {
            collected.extend_from_slice(last);
            &collected
        };
        self.settle(win, ticket.io, total, whole)
    }

    /// 要求の終端を kome へ伝え、ゲストから見える結果を書いてから公開する。
    #[flux_rs::spec(fn(&mut Self, &mut Windows, IoId, IoOutcome, &[u8]) -> Result<(), End>)]
    fn settle(&mut self, win: &mut Windows, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
        let completion = Completion::new(self.instance, CompletionKind::Io { io, outcome });
        let open = self.enter(Frame::Kome(KomeOp::Complete));
        let completed = self.kernel.complete(completion);
        self.leave(open);
        match completed {
            Ok(IoSettled::Held(outcome)) => {
                win.enter_io(io)?;
                if win.waiting_on(io) {
                    let (mut env, mut loans) = self.entered(win)?;
                    win.io_settled(&mut loans, &mut env, io, outcome, data)?;
                    let open = self.enter(Frame::Kome(KomeOp::PublishIo));
                    let published = self.kernel.publish_io(io);
                    self.leave(open);
                    published?;
                } else {
                    // 待っていたスレッドは既に終わった。結果を見る者はいない。
                    let open = self.enter(Frame::Kome(KomeOp::ReleaseIo));
                    let released = self.kernel.release_io(io);
                    self.leave(open);
                    released?;
                }
                Ok(())
            }
            Ok(IoSettled::Orphaned(_)) | Err(Error::Refused(Refusal::IoSettled) | Error::Stale(_)) => Ok(()),
            // 二度目の完了、回収した後の完了は、ホストの重複として捨てる。
            Err(error) => Err(End::from(error)),
        }
    }
}
