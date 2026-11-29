//! 記録だけを応答とするホスト。
//!
//! 要求を一つ受けるごとに記録の次のやり取りと比べ、同じなら記録の応答を返す。違えば、その
//! 位置を食い違いとして覚え、[`Control::halted`] で実行を止める (止まるまでの要求には何も
//! 成功させない)。食い違った後の実行の結果は使わない。
//!
//! 再利用したホストは、前の実行の要求の (取消の後に遅れた) 終端を返すことがあり、記録にも
//! 入る。実行統括はそれを、この実行の要求と取り違えずに捨て ([`crate::host::Control::begin`])、
//! 同じ時刻で取り出し直す。再生も、記録の開始の識別と違う実行の終端は照合せずに読み飛ばし、
//! 次の取り出しの記録へ進む。

use kome::{Instant, InstanceId, IoId};

use super::recorder::ticket_key;
use super::{Divergence, Event, IoKey, Polled};
use crate::host::{Clock, WallClock, Console, Control, FileToken, Finished, HostPath, Input, InputEvent, OpenHow, Opened, Sound, Speaker, Screen, Frame, Storage, StorageError, Stream, Ticket, Transfer};

/// 記録を再生するホスト。
#[derive(Debug)]
pub struct Replayer {
    events: Vec<Event>,
    at: usize,
    /// 受けた要求の、記録の形から実際の ID へ。
    ios: Vec<(IoKey, IoId)>,
    /// 最後に返した時刻。
    now: Instant,
    /// 最後に返した壁時計 (記録と食い違った後もこれを返す)。
    wall: WallClock,
    /// 記録の開始 ([`Event::Begin`]) が返した、この実行の識別。
    instance: Option<u64>,
    divergence: Option<Divergence>,
}

impl Replayer {
    /// `events` を再生する。
    #[must_use]
    pub const fn new(events: Vec<Event>) -> Replayer {
        Replayer { events, at: 0, ios: Vec::new(), now: Instant::ZERO, wall: WallClock { utc: WallClock::EPOCH_1970, bias: 0 }, instance: None, divergence: None }
    }

    /// 再生を終える。食い違いがあった、または記録が残っていれば、その位置。
    pub fn finish(self) -> Result<(), Divergence> {
        if let Some(divergence) = self.divergence {
            return Err(divergence);
        }
        match self.events.get(self.at) {
            Some(event) => Err(Divergence { index: self.at, expected: Some(event.clone()), got: None }),
            None => Ok(()),
        }
    }

    /// 次のやり取りが `same` なら取り出す。違えば食い違いを覚える。
    fn take(&mut self, got: impl FnOnce() -> String, same: impl FnOnce(&Event) -> bool) -> Option<Event> {
        if self.divergence.is_some() {
            return None;
        }
        match self.events.get(self.at) {
            Some(event) if same(event) => {
                self.at = self.at.saturating_add(1);
                Some(event.clone())
            }
            expected => {
                self.divergence = Some(Divergence { index: self.at, expected: expected.cloned(), got: Some(got()) });
                None
            }
        }
    }

    fn diverge(&mut self, got: String) {
        if self.divergence.is_none() {
            let index = self.at.saturating_sub(1);
            self.divergence = Some(Divergence { index, expected: self.events.get(index).cloned(), got: Some(got) });
        }
    }

    /// 記録の終端を、受けた要求の ID で表す。
    fn finished(&mut self, polled: Polled) -> Option<Finished> {
        let io = self.ios.iter().find(|(key, _)| *key == polled.ticket.io).map(|(_, io)| *io);
        let Some(io) = io else {
            self.diverge(format!("受けていない要求の終端 {:?}", polled.ticket));
            return None;
        };
        Some(Finished { ticket: Ticket { io, part: polled.ticket.part }, outcome: polled.outcome, data: polled.data })
    }
}

impl Storage for Replayer {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let event = self.take(|| format!("open {path:?} {how:?}"), |event| matches!(event, Event::Open { path: p, how: h, .. } if p == path && *h == how));
        let Some(Event::Open { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }

    fn close(&mut self, file: FileToken) {
        self.take(|| format!("close {file:?}"), |event| matches!(event, Event::Close { file: f } if *f == file));
    }

    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        let key = ticket_key(ticket);
        let same = |event: &Event| matches!(event, Event::Submit { ticket: t, transfer: d, now: n } if *t == key && *d == transfer && *n == now);
        if self.take(|| format!("submit {key:?} {transfer:?} {now:?}"), same).is_some() && !self.ios.iter().any(|(known, _)| *known == key.io) {
            self.ios.push((key.io, ticket.io));
        }
    }

    fn cancel(&mut self, io: IoId, now: Instant) {
        let key = IoKey::of(io);
        self.take(|| format!("cancel {key:?} {now:?}"), |event| matches!(event, Event::Cancel { io: i, now: n } if *i == key && *n == now));
    }

    fn poll(&mut self, now: Instant) -> Option<Finished> {
        loop {
            let event = self.take(|| format!("poll {now:?}"), |event| matches!(event, Event::Poll { now: n, .. } if *n == now));
            let Some(Event::Poll { finished: Some(polled), .. }) = event else { return None };
            if Some(polled.ticket.io.issuer) == self.instance {
                return self.finished(polled);
            }
            // 前の実行の要求の終端。実行統括は捨てて同じ時刻で取り出し直すので、次の記録へ進む。
        }
    }

    fn next_ready(&mut self) -> Option<Instant> {
        let event = self.take(|| "next_ready".to_owned(), |event| matches!(event, Event::NextReady { .. }));
        let Some(Event::NextReady { at }) = event else { return None };
        at
    }
}

impl Clock for Replayer {
    fn now(&mut self) -> Instant {
        if let Some(Event::Now { at }) = self.take(|| "now".to_owned(), |event| matches!(event, Event::Now { .. })) {
            self.now = at;
        }
        self.now
    }

    fn wall(&mut self) -> WallClock {
        if let Some(Event::Wall { at }) = self.take(|| "wall".to_owned(), |event| matches!(event, Event::Wall { .. })) {
            self.wall = at;
        }
        self.wall
    }

    fn sleep_until(&mut self, at: Instant) {
        self.take(|| format!("sleep_until {at:?}"), |event| matches!(event, Event::Sleep { at: a } if *a == at));
    }

    fn ran(&mut self, steps: u64) {
        self.take(|| format!("ran {steps}"), |event| matches!(event, Event::Ran { steps: s } if *s == steps));
    }
}

impl Input for Replayer {
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        let event = self.take(|| format!("input {now:?}"), |event| matches!(event, Event::Input { now: n, .. } if *n == now));
        let Some(Event::Input { event, .. }) = event else { return None };
        event
    }

    fn next_input(&mut self) -> Option<Instant> {
        let event = self.take(|| "next_input".to_owned(), |event| matches!(event, Event::NextInput { .. }));
        let Some(Event::NextInput { at }) = event else { return None };
        at
    }
}

impl Screen for Replayer {
    // 画面はゲストへ何も返さないので、再生では捨てる。
    fn frame(&mut self, _frame: Frame) {}
}

impl Speaker for Replayer {
    // 音はゲストへ何も返さない出力で、記録にも無い (再生は音を鳴らさない)。
    fn sound(&mut self, _sound: Sound) {}
}

impl Console for Replayer {
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
        let event = self.take(|| format!("write {stream:?} {} バイト", bytes.len()), |event| matches!(event, Event::Write { stream: s, bytes: b, .. } if *s == stream && b == bytes));
        let Some(Event::Write { result, .. }) = event else { return Err(StorageError::Failed) };
        result
    }
}

impl Control for Replayer {
    fn begin(&mut self) -> InstanceId {
        let event = self.take(|| "begin".to_owned(), |event| matches!(event, Event::Begin { .. }));
        // 食い違ったら、どの識別でも実行は次の判断で止まる (halted)。
        let Some(Event::Begin { instance }) = event else { return InstanceId::new(0) };
        self.instance = Some(instance);
        InstanceId::new(instance)
    }

    fn halted(&mut self) -> bool {
        if self.divergence.is_some() {
            return true;
        }
        if matches!(self.events.get(self.at), Some(Event::Halted)) {
            self.at = self.at.saturating_add(1);
            return true;
        }
        false
    }
}
