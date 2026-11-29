//! 任意のホストを包み、やり取りを全て記録する。

use kome::{Instant, InstanceId, IoId};

use super::{Event, IoKey, Polled, TicketKey};
use crate::host::{Clock, WallClock, Console, Control, FileToken, Finished, HostPath, Input, InputEvent, OpenHow, Opened, Sound, Speaker, Screen, Frame, Storage, StorageError, Stream, Ticket, Transfer};

/// やり取りを記録するホスト。応答は包んだホストのものをそのまま返す。
#[derive(Debug)]
pub struct Recorder<H> {
    host: H,
    events: Vec<Event>,
}

impl<H> Recorder<H> {
    /// `host` を包む。
    pub const fn new(host: H) -> Recorder<H> {
        Recorder { host, events: Vec::new() }
    }

    /// 包んだホストと、記録したやり取りの列。
    pub fn into_parts(self) -> (H, Vec<Event>) {
        (self.host, self.events)
    }
}

/// 転送の識別の記録の形。
pub(super) const fn ticket_key(ticket: Ticket) -> TicketKey {
    TicketKey { io: IoKey::of(ticket.io), part: ticket.part }
}

impl<H: Storage> Storage for Recorder<H> {
    fn open(&mut self, path: &HostPath, how: OpenHow) -> Result<Opened, StorageError> {
        let result = self.host.open(path, how);
        self.events.push(Event::Open { path: path.clone(), how, result });
        result
    }

    fn close(&mut self, file: FileToken) {
        self.host.close(file);
        self.events.push(Event::Close { file });
    }

    fn submit(&mut self, ticket: Ticket, transfer: Transfer, now: Instant) {
        self.events.push(Event::Submit { ticket: ticket_key(ticket), transfer: transfer.clone(), now });
        self.host.submit(ticket, transfer, now);
    }

    fn cancel(&mut self, io: IoId, now: Instant) {
        self.host.cancel(io, now);
        self.events.push(Event::Cancel { io: IoKey::of(io), now });
    }

    fn poll(&mut self, now: Instant) -> Option<Finished> {
        let finished = self.host.poll(now);
        let polled = finished.as_ref().map(|finished| Polled {
            ticket: ticket_key(finished.ticket),
            outcome: finished.outcome,
            data: finished.data.clone(),
        });
        self.events.push(Event::Poll { now, finished: polled });
        finished
    }

    fn next_ready(&mut self) -> Option<Instant> {
        let at = self.host.next_ready();
        self.events.push(Event::NextReady { at });
        at
    }
}

impl<H: Clock> Clock for Recorder<H> {
    fn now(&mut self) -> Instant {
        let at = self.host.now();
        self.events.push(Event::Now { at });
        at
    }

    fn wall(&mut self) -> WallClock {
        let at = self.host.wall();
        self.events.push(Event::Wall { at });
        at
    }

    fn sleep_until(&mut self, at: Instant) {
        self.host.sleep_until(at);
        self.events.push(Event::Sleep { at });
    }

    fn ran(&mut self, steps: u64) {
        self.host.ran(steps);
        self.events.push(Event::Ran { steps });
    }
}

impl<H: Console> Console for Recorder<H> {
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<(), StorageError> {
        let result = self.host.write(stream, bytes);
        self.events.push(Event::Write { stream, bytes: bytes.to_vec(), result });
        result
    }
}

impl<H: Screen> Screen for Recorder<H> {
    // 画面もゲストへ何も返さない出力なので、記録せずに渡すだけ。
    fn frame(&mut self, frame: Frame) {
        self.host.frame(frame);
    }
}

impl<H: Speaker> Speaker for Recorder<H> {
    // 音はゲストへ何も返さない出力なので、記録せずに渡すだけ (再生の結果を変えない)。
    fn sound(&mut self, sound: Sound) {
        self.host.sound(sound);
    }
}

impl<H: Input> Input for Recorder<H> {
    fn input(&mut self, now: Instant) -> Option<InputEvent> {
        let event = self.host.input(now);
        self.events.push(Event::Input { now, event: event.clone() });
        event
    }

    fn next_input(&mut self) -> Option<Instant> {
        let at = self.host.next_input();
        self.events.push(Event::NextInput { at });
        at
    }
}

impl<H: Control> Control for Recorder<H> {
    fn begin(&mut self) -> InstanceId {
        let instance = self.host.begin();
        self.events.push(Event::Begin { instance: instance.get() });
        instance
    }

    // 実行を止める答えは実行の結果を変える入力なので記録する。止めない答えは、問われるたびに
    // 同じなので記録しない (再生は、記録の次が止める答えでなければ止めない)。
    fn halted(&mut self) -> bool {
        let halted = self.host.halted();
        if halted {
            self.events.push(Event::Halted);
        }
        halted
    }
}
