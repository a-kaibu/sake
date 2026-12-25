//! 記憶域とコンソールへの要求: ホストへ出し、終端を受け取り、kome とゲストへ伝える。

use kome::{Completion, CompletionKind, Error, IoId, IoOutcome, IoSettled, Refusal};

use super::flight::InFlight;
use super::{Executor, Runtime};
use crate::end::{Broken, End};
use crate::guest::len64;
use crate::host::{Finished, Host, Ticket};
use crate::win::{Outgoing, Windows};
use sake_meter::{Frame, KomeOp};

impl<H: Host, X: Executor> Runtime<H, X> {
    /// 要求の中身をホストへ渡す。コンソールへの出力は、その場で終える。
    ///
    /// # 契約
    /// - 前: `io` は中身を覚えた要求 @caller
    /// - 拒む: 中身の無い要求、コンソールへ書けない、または終端を伝えられなければ `End`
    /// - 後: 記憶の転送ならホストへ渡して転送中に覚える。コンソールへの出力なら書いてその場で終端させる
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 中身を取り出した後やコンソールへ書いた後で止まる
    /// - 順序: 中身を取り出してから、ホストへ渡すか書く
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
    ///
    /// # 契約
    /// - 拒む: 終わった転送を扱えなければ `End`
    /// - 後: ホストが kome の時刻 (期限を処理し終えた時刻) までに終えた転送を全て扱う (続きを出すか終端させる)
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 前の転送を扱った後で止まる
    /// - 順序: ホストが返した順に扱う
    pub(super) fn collect(&mut self, win: &mut Windows) -> Result<(), End> {
        // kome が期限を処理し終えた時刻までに終えたものだけ (Runtime::inputs と同じ時刻で揃える)。
        let now = self.kernel.now();
        while let Some(finished) = self.host.poll(now) {
            self.finished(win, finished)?;
        }
        Ok(())
    }

    /// 転送が一つ終わった。要求の全体が終わったら終端させ、短ければ続きを出す。
    ///
    /// # 契約
    /// - 拒む: 続きの転送を作れない、記録が消えた、または終端を伝えられなければ `End`
    /// - 後: 重複と前の転送の通知は捨てる。短い転送で取り消していなければ続きを出す。そうでなければ要求の全体を終端させる
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — 受け取ったデータを足した後で止まる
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
    ///
    /// # 契約
    /// - 拒む: kome が重複でない理由で終端を拒む、または結果を書けなければ `End`
    /// - 後: kome へ終端を伝え、待つスレッドがあれば結果をゲストへ書いてから公開し、無ければ手放す。重複の完了は捨てる
    /// - 変える: self, win
    /// - 失敗: 変えうる self, win — kome へ終端を伝えた後で止まる
    /// - 順序: 結果をゲストへ書いてから公開する
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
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
                    win.io_settled(&mut self.env(), io, outcome, data)?;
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
