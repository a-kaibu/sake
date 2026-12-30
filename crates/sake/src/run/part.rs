//! 途中で止め、手放し、保存した続きへ渡す。

use super::*;

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// 実行を終える。終わり方に依らず、ホストの資源 (開いたファイル・音の流れ) を返し
    /// ([`Windows::release_hosts`])、ホストへ出している要求は取り消しを求め、渡していない出力は、
    /// 渡し方が [`Delivery::Host`] ならホストへ渡し、そうでなければ返す。
    pub(crate) fn stop(self, win: &mut Windows, end: End) -> Stopped<H> {
        self.stop_keeping(win, end).0
    }

    /// [`Runtime::stop`] と同じく終え、葉の DLL の状態も返す。
    pub(super) fn stop_keeping(mut self, win: &mut Windows, end: End) -> (Stopped<H>, L) {
        let open = self.enter(Frame::Phase(Phase::Finish));
        let (mut env, mut loans) = self.lent_env();
        win.release_hosts(&mut loans, &mut env);
        self.leave(open);
        self.note_end(win, &end);
        if let Some(meter) = self.executor.meter() {
            win.name_images(meter);
        }
        self.parted(end)
    }

    /// 互換層を作る前に終える (ホストの資源はまだ渡していない)。
    pub(super) fn abandon(self, end: End) -> Stopped<H> {
        self.parted(end).0
    }

    /// 出している要求に取消を求め、出力を渡して、終わりと葉の DLL の状態に分ける。
    fn parted(mut self, end: End) -> (Stopped<H>, L) {
        let now = self.host.now();
        for (io, entry) in &mut self.state.in_flight {
            if !entry.cancel {
                entry.cancel = true;
                self.host.cancel(*io, now);
            }
        }
        self.note_outputs();
        self.flush();
        let outcome = Outcome { end, steps: self.state.steps, time: self.kernel.now(), peak_guest_bytes: self.backings.peak_bytes() };
        (Stopped { outcome, outputs: self.held.into_iter().collect(), host: self.host }, self.leaves)
    }

    /// 区切り一つ分を実行して、外との通信を運ぶ。終われば終わり方。
    ///
    /// 区切りはいつも待たずに返させる。区切りの途中でゲストが外へつなぎ始めて止まれば、返事は `courier` が
    /// 運ぶまで来ないので、実行の側で眠ると止まったことになる。待つのはここで行う。
    pub(super) fn carried<C: Courier<L>>(&mut self, win: &mut Windows, courier: &mut C) -> Result<Option<End>, End> {
        let (until, requests) = match self.pump(win, Slice { steps: CARRIED_SLICE, wait: Wait::Return })? {
            Next::Ended(end) => return Ok(Some(end)),
            Next::Paused(Pause::Budget | Pause::Backlog) => (None, None),
            Next::Paused(Pause::Idle { until, host }) => (until, Some(host)),
        };
        let bells = courier.carry(&mut self.leaves)?;
        let rung = !bells.is_empty();
        for bell in bells {
            self.kernel.signal(bell.process, bell.object, SignalOp::Set(1))?;
        }
        let Some(requests) = requests else { return Ok(None) };
        if !rung {
            if courier.awaiting(&mut self.leaves) {
                let nap = Instant::from_nanos(self.host.now().nanos().saturating_add(CARRIED_NAP));
                self.host.sleep_until(until.into_iter().fold(nap, Instant::min));
            } else {
                match (until, requests) {
                    (_, Requests::Unannounced) => self.host.await_ready(until),
                    (Some(until), Requests::Settled) => self.host.sleep_until(until),
                    (None, Requests::Settled) => return Ok(Some(End::Hung)),
                }
            }
        }
        Ok(None)
    }
}
