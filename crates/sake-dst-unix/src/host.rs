//! 世界の中のホスト: 仮想の時計、出力を受け、台本の通りに失敗する標準出力、実行を断る所。

use kome::{Duration, Instant, InstanceId};
use sake_core::host::{Clock, Console, Control, Runs, StorageError, Stream, WallClock, Work, Written};

/// 標準出力か標準エラー出力の、一回の書き込みを断る形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// ホストの失敗。
    Fails(StorageError),
    /// 読み手が閉じている (ゲストには SIGPIPE)。
    Unread,
}

/// 何回目の書き込みを断るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsoleFault {
    /// 何回目の書き込みか (0 から)。
    pub nth: u32,
    /// 断り方。
    pub refusal: Refusal,
}

/// 世界の中のホスト。
#[derive(Debug)]
pub struct Host {
    now: Instant,
    wall: WallClock,
    step_cost: Duration,
    halt_after: Option<u64>,
    console: Vec<ConsoleFault>,
    writes: u32,
    ran: u64,
    runs: Runs,
    out: Vec<u8>,
    err: Vec<u8>,
}

impl Host {
    pub(crate) fn new(wall: WallClock, step_cost: Duration, halt_after: Option<u64>, console: Vec<ConsoleFault>) -> Host {
        Host { now: Instant::ZERO, wall, step_cost, halt_after, console, writes: 0, ran: 0, runs: Runs::default(), out: Vec::new(), err: Vec::new() }
    }

    /// 終わったときの時刻と、標準出力、標準エラー出力。
    #[must_use]
    pub fn seen(self) -> (Instant, Vec<u8>, Vec<u8>) {
        (self.now, self.out, self.err)
    }
}

impl Clock for Host {
    fn now(&mut self) -> Instant {
        self.now
    }

    fn wall(&mut self) -> WallClock {
        WallClock { utc: self.wall.utc.saturating_add(self.now.nanos() / 100), bias: self.wall.bias }
    }

    fn sleep_until(&mut self, at: Instant) {
        self.now = self.now.max(at);
    }

    fn ran(&mut self, Work { steps, pixels: _ }: Work) {
        self.ran = self.ran.saturating_add(steps);
        let nanos = self.step_cost.nanos().saturating_mul(steps);
        self.now = self.now.checked_add(Duration::from_nanos(nanos)).unwrap_or(self.now);
    }
}

impl Console for Host {
    fn write(&mut self, stream: Stream, bytes: &[u8]) -> Result<Written, StorageError> {
        let nth = self.writes;
        self.writes = self.writes.saturating_add(1);
        match self.console.iter().find(|fault| fault.nth == nth).map(|fault| fault.refusal) {
            Some(Refusal::Fails(error)) => Err(error),
            Some(Refusal::Unread) => Ok(Written::Unread),
            None => {
                match stream {
                    Stream::Out => self.out.extend_from_slice(bytes),
                    Stream::Err => self.err.extend_from_slice(bytes),
                }
                Ok(Written::All)
            }
        }
    }
}

impl Control for Host {
    fn begin(&mut self) -> InstanceId {
        self.runs.next()
    }

    fn halted(&mut self) -> bool {
        self.halt_after.is_some_and(|after| self.ran >= after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_named_write_is_refused() {
        let faults = vec![ConsoleFault { nth: 1, refusal: Refusal::Unread }, ConsoleFault { nth: 2, refusal: Refusal::Fails(StorageError::Failed) }];
        let mut host = Host::new(WallClock::FIXED, Duration::from_nanos(3), Some(10), faults);
        assert_eq!(host.write(Stream::Out, b"a"), Ok(Written::All));
        assert_eq!(host.write(Stream::Out, b"b"), Ok(Written::Unread));
        assert_eq!(host.write(Stream::Err, b"c"), Err(StorageError::Failed));
        assert_eq!(host.write(Stream::Err, b"d"), Ok(Written::All));
        assert!(!host.halted());
        host.ran(Work::steps(10));
        assert!(host.halted());
        let (now, out, err) = host.seen();
        assert_eq!((now.nanos(), out, err), (30, b"a".to_vec(), b"d".to_vec()));
    }
}
