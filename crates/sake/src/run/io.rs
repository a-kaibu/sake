//! 記憶域とコンソールへの要求: ホストへ出し、終端を受け取り、kome とゲストへ伝える。

use kome::{Completion, CompletionKind, Error, IoId, IoOutcome, IoSettled, Refusal};

use super::flight::InFlight;
use super::{Executor, INSTANCE, Runtime};
use crate::end::{Broken, End};
use crate::guest::len64;
use crate::host::{Finished, Host, Ticket};
use crate::win::{Outgoing, Windows};

impl<H: Host, X: Executor> Runtime<H, X> {
    /// 要求の中身をホストへ渡す。コンソールへの出力は、その場で終える。
    pub(super) fn submit(&mut self, win: &mut Windows, io: IoId) -> Result<(), End> {
        let outgoing = self.outgoing.remove(&io).ok_or(End::Broken(Broken::State("中身の無い要求")))?;
        match outgoing {
            Outgoing::Storage(transfer) => {
                let now = self.host.now();
                self.host.submit(Ticket { io, part: 0 }, transfer.clone(), now);
                self.in_flight.insert(io, InFlight { transfer, part: 0, done: 0, data: Vec::new(), cancel: false });
                Ok(())
            }
            Outgoing::Console { stream, data } => {
                self.host.write(stream, &data).map_err(End::Host)?;
                self.settle(win, io, IoOutcome::Done { transferred: len64(data.len()) }, &[])
            }
        }
    }

    /// ホストから終端した要求を受け取る。
    pub(super) fn collect(&mut self, win: &mut Windows) -> Result<(), End> {
        let now = self.host.now();
        while let Some(finished) = self.host.poll(now) {
            self.finished(win, finished)?;
        }
        Ok(())
    }

    /// 転送が一つ終わった。要求の全体が終わったら終端させ、短ければ続きを出す。
    fn finished(&mut self, win: &mut Windows, finished: Finished) -> Result<(), End> {
        let Finished { ticket, outcome, data } = finished;
        // 終端させた後の通知、前の転送の通知は、ホストの重複として捨てる。
        let Some(entry) = self.in_flight.get_mut(&ticket.io).filter(|entry| entry.part == ticket.part) else { return Ok(()) };
        let total = match outcome {
            IoOutcome::Done { transferred } => {
                let bytes = data.get(..usize::try_from(transferred).unwrap_or(usize::MAX)).unwrap_or(&data);
                entry.data.extend_from_slice(bytes);
                entry.done = entry.done.saturating_add(transferred).min(entry.total());
                if transferred > 0 && entry.done < entry.total() && !entry.cancel {
                    let rest = entry.rest().ok_or(End::Broken(Broken::State("続きの転送を作れない")))?;
                    entry.part = entry.part.saturating_add(1);
                    let next = Ticket { io: ticket.io, part: entry.part };
                    let now = self.host.now();
                    self.host.submit(next, rest, now);
                    return Ok(());
                }
                IoOutcome::Done { transferred: entry.done }
            }
            IoOutcome::Failed { error, transferred } => IoOutcome::Failed { error, transferred: entry.done.saturating_add(transferred) },
            IoOutcome::Cancelled { transferred } => IoOutcome::Cancelled { transferred: entry.done.saturating_add(transferred) },
        };
        let entry = self.in_flight.remove(&ticket.io).ok_or(End::Broken(Broken::State("転送の記録が消えた")))?;
        self.settle(win, ticket.io, total, &entry.data)
    }

    /// 要求の終端を kome へ伝え、ゲストから見える結果を書いてから公開する。
    fn settle(&mut self, win: &mut Windows, io: IoId, outcome: IoOutcome, data: &[u8]) -> Result<(), End> {
        let completion = Completion::new(INSTANCE, CompletionKind::Io { io, outcome });
        match self.kernel.complete(completion) {
            Ok(IoSettled::Held(outcome)) => {
                if win.waiting_on(io) {
                    win.io_settled(&mut self.env(), io, outcome, data)?;
                    self.kernel.publish_io(io)?;
                } else {
                    // 待っていたスレッドは既に終わった。結果を見る者はいない。
                    self.kernel.release_io(io)?;
                }
                Ok(())
            }
            Ok(IoSettled::Orphaned(_)) => Ok(()),
            // 二度目の完了、回収した後の完了は、ホストの重複として捨てる。
            Err(Error::Refused(Refusal::IoSettled) | Error::Stale(_)) => Ok(()),
            Err(error) => Err(End::from(error)),
        }
    }
}
