//! `poll` (xnu の 230) と `select` (93)。起きたことと待ち方の決め方は [`sake_mac_core::poll`] が持ち、ここは記述子の様子を
//! 調べて待つ。
//!
//! 他のプロセスが居なければ、待つ記述子の様子を変えられるのは標準入力と機械の外の相手だけ。どちらも無い待ちは、時間が
//! 限られていれば過ぎるまで眠り、限りが無ければ確かめていない使い方として止める。他のプロセスが居れば、順番を譲って調べ直す。

use kome::Instant;
use sake_core::host::{Clock, Console};
use sake_files::Shut;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::poll::{self, Idle, Next, State};
use sake_process::input::{Arrival, Input, Span};

use super::{Answer, BAD_ADDRESS, Service, Stop};
use crate::end::{Case, End};

/// `struct pollfd` の長さ。
const RECORD: usize = 8;
/// 一度に待てる記述子の上限。
const MOST: u64 = 1024;
/// 確かめていない使い方。
const UNKNOWN: Stop = Stop::Unmeasured(Case::Poll);
/// `EINVAL`。
const INVALID_ARGUMENT: u8 = 22;
/// `EBADF`。
const BAD_DESCRIPTOR: u8 = 9;

/// 待てる記述子の様子と、その様子を変えられる者。
#[derive(Clone, Copy, Default)]
struct Seen {
    state: State,
    input: bool,
    outside: bool,
}

/// 記述子を一通り調べた答えと、待つときの相手。
#[derive(Clone, Copy, Default)]
struct Watch {
    happened: u64,
    input: bool,
    outside: bool,
}

/// `select` の三つの組のうち、読みと書きの一つ。
struct Set {
    at: u64,
    wanted: Vec<u32>,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 記述子 `fd` の様子。開いていなければ `None`。
    fn seen(&mut self, fd: i32) -> Result<Option<Seen>, Stop> {
        let Ok(beyond) = self.files.beyond(fd) else { return Ok(None) };
        Ok(Some(match beyond {
            Some(super::INPUT) => {
                let arrival = self.input.wait(Some(Span::from_nanos(0))).map_err(End::Host)?;
                // (書き手が閉じた入力は、読み残しがあっても切れている。全て読んだ後も、終わりを読める)
                let state = match arrival {
                    Arrival::Bytes => State { readable: true, read_ended: self.input.closed().map_err(End::Host)?, ..State::default() },
                    Arrival::Ended => State { readable: true, read_ended: true, ..State::default() },
                    Arrival::Nothing => State::default(),
                };
                Seen { state, input: true, outside: false }
            }
            Some(_) => Seen { state: State { writable: true, ..State::default() }, ..Seen::default() },
            None => {
                let ready = self.files.ready(fd)?;
                let (halves, outside) = if self.files.socket_facts(fd).is_ok() { (self.files.internet_halves(fd)?, self.files.internet_outside(fd)?) } else { (Shut::default(), false) };
                Seen { state: State { readable: ready.read, writable: ready.write, read_ended: halves.read, write_ended: halves.write }, input: false, outside }
            }
        }))
    }

    /// 調べて何も起きていなければ待ち、起きるか時間が過ぎるまで調べ直す。`look` は記述子を一通り調べる。
    fn settle(&mut self, limit: Option<u64>, mut look: impl FnMut(&mut Self) -> Result<Watch, Stop>) -> Result<u64, Stop> {
        loop {
            let watch = look(self)?;
            if watch.happened != 0 {
                break self.over(watch.happened);
            }
            if self.libc.kin.company && limit != Some(0) {
                return self.shared(limit, watch);
            }
            let idle = Idle { now: self.host.now().nanos(), until: self.pending.until.map(Instant::nanos), limit, input: watch.input, outside: watch.outside };
            match poll::next(idle) {
                Next::Over => break self.over(0),
                Next::Again(until) => {
                    self.pending.until = until.map(Instant::from_nanos);
                    return Err(Stop::Wait);
                }
                Next::Input(left) => {
                    if self.input.wait(left.map(Span::from_nanos)).map_err(End::Host)? == Arrival::Nothing {
                        break self.over(0);
                    }
                }
                Next::Sleep(until) => {
                    self.host.sleep_until(Instant::from_nanos(until));
                    break self.over(0);
                }
                Next::Endless => return Err(UNKNOWN),
            }
        }
    }

    /// 持ち越した期限。まだ無ければ `now` から `limit` の後 (限りが無ければ無い)。
    const fn deadline(&self, now: u64, limit: Option<u64>) -> Option<u64> {
        if let Some(at) = self.pending.until {
            return Some(at.nanos());
        }
        if let Some(limit) = limit {
            return Some(now.saturating_add(limit));
        }
        None
    }

    /// 他のプロセスが居るときの待ち: 記述子の様子は他のプロセスが変えうるので、順番を譲ってから調べ直す。
    fn shared(&mut self, limit: Option<u64>, watch: Watch) -> Result<u64, Stop> {
        let now = self.host.now().nanos();
        let until = self.deadline(now, limit);
        if until.is_some_and(|until| now >= until) {
            return self.over(0);
        }
        self.pending.until = until.map(Instant::from_nanos);
        Err(match until {
            _ if watch.input || watch.outside => Stop::Wait,
            Some(until) => Stop::Sleeping(until.saturating_add(super::BOOTED)),
            None => Stop::Blocked,
        })
    }

    /// 待ち終えて、持ち越した期限を忘れる。
    const fn over(&mut self, happened: u64) -> Result<u64, Stop> {
        self.pending.until = None;
        Ok(happened)
    }

    /// poll(2)。`at` から `count` 個の pollfd、`timeout` は待つミリ秒 (-1 は限りなし)。
    pub(super) fn poll(&mut self, at: u64, count: u64, timeout: i32) -> Answer {
        let Some(limit) = poll::milliseconds(timeout) else { return Err(UNKNOWN) };
        if count > MOST {
            return Err(UNKNOWN);
        }
        let size = usize::try_from(count).map_err(|_| UNKNOWN)?.saturating_mul(RECORD);
        let mut table = self.take(at, size)?;
        if table.len() < size {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        let happened = self.settle(limit, |service| {
            let mut watch = Watch::default();
            for record in table.as_chunks_mut::<RECORD>().0 {
                let [d0, d1, d2, d3, e0, e1, r0, r1] = record;
                let fd = i32::from_le_bytes([*d0, *d1, *d2, *d3]);
                let events = u16::from_le_bytes([*e0, *e1]);
                let returned = if fd < 0 {
                    0
                } else if let Some(seen) = service.seen(fd)? {
                    watch.input |= seen.input && events & poll::READABLE != 0;
                    watch.outside |= seen.outside;
                    poll::returned(events, seen.state)
                } else {
                    poll::INVALID
                };
                [*r0, *r1] = returned.to_le_bytes();
                watch.happened = watch.happened.saturating_add(u64::from(returned != 0));
            }
            Ok(watch)
        })?;
        self.give(at, &table)?;
        Ok((happened, 0))
    }

    /// `at` の `count` 個ぶんの `fd_set`。番地が 0 なら組は無い。
    fn set(&mut self, at: u64, count: u32) -> Result<Set, Stop> {
        if at == 0 {
            return Ok(Set { at, wanted: Vec::new() });
        }
        let size = usize::try_from(poll::words(count).ok_or(UNKNOWN)?).map_err(|_| UNKNOWN)?.saturating_mul(4);
        let bytes = self.take(at, size)?;
        if bytes.len() < size {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        Ok(Set { at, wanted: poll::members(&words, count) })
    }

    /// 起きた記述子を `set` の番地へ書く。
    fn mark(&mut self, set: &Set, ready: &[u32], count: u32) -> Result<(), Stop> {
        if set.at == 0 {
            return Ok(());
        }
        let length = usize::try_from(poll::words(count).ok_or(UNKNOWN)?).map_err(|_| UNKNOWN)?;
        let bytes: Vec<u8> = poll::set(ready, length).into_iter().flat_map(u32::to_le_bytes).collect();
        self.give(set.at, &bytes).map(|_| ())
    }

    /// select(2)。`count` 未満の番号の記述子を、読み・書き・例外の組の番地で待つ。`timeout` は `struct timeval` の番地。
    pub(super) fn select(&mut self, count: i32, sets: (u64, u64, u64), timeout: u64) -> Answer {
        let count = u32::try_from(count).map_err(|_| UNKNOWN)?;
        let (read, write, except) = sets;
        let (read, write, except) = (self.set(read, count)?, self.set(write, count)?, self.set(except, count)?);
        // (帯域外のデータを待つ組の答え方は、確かめていない)
        if !except.wanted.is_empty() {
            return Err(UNKNOWN);
        }
        let limit = if timeout == 0 {
            None
        } else {
            let bytes = self.take(timeout, 16)?;
            let value = bytes.as_array().copied().ok_or(Stop::Errno(BAD_ADDRESS))?;
            Some(poll::timeval(value).ok_or(Stop::Errno(INVALID_ARGUMENT))?)
        };
        let mut readable = Vec::new();
        let mut writable = Vec::new();
        let happened = self.settle(limit, |service| {
            let mut watch = Watch::default();
            readable.clear();
            writable.clear();
            for (wanted, found, reading) in [(&read.wanted, &mut readable, true), (&write.wanted, &mut writable, false)] {
                for &number in wanted {
                    let seen = service.seen(i32::try_from(number).map_err(|_| UNKNOWN)?)?.ok_or(Stop::Errno(BAD_DESCRIPTOR))?;
                    watch.input |= seen.input && reading;
                    watch.outside |= seen.outside;
                    if if reading { seen.state.readable } else { seen.state.writable } {
                        found.push(number);
                        watch.happened = watch.happened.saturating_add(1);
                    }
                }
            }
            Ok(watch)
        })?;
        self.mark(&read, &readable, count)?;
        self.mark(&write, &writable, count)?;
        self.mark(&except, &[], count)?;
        Ok((happened, 0))
    }
}
