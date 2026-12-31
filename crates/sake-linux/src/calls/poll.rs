//! poll(2) と ppoll(2)。記述子のどれかが使えるまで待つ。

use kome::Instant;
use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::{host_len, le_bytes};
use sake_core::host::{Clock, Console, Control};
use sake_files::Ready;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::time::{self, SECOND};

use crate::calls::Service;
use crate::calls::files::failure;
use crate::calls::signal::SET;
use crate::disk::{DESCRIPTORS, Port};
use crate::end::{Case, End};
use crate::errno::Errno;
use crate::input::{Arrival, Input, Span};
use crate::mman::{Failure, Waits};

mod seen;
mod select;

pub(super) use self::seen::happened;
use self::seen::{Asking, READABLE, Seen, Watched};

/// pollfd のバイト数。
const RECORD: u64 = 8;
/// pollfd の中の、起きたことの欄の場所。
const RETURNED: u64 = 6;

/// 待たない。
const NOW: Span = Span::from_nanos(0);
/// 1 ミリ秒のナノ秒。
const MILLISECOND: u64 = 1_000_000;
/// timespec のバイト数 (秒とナノ秒が 64 ビットずつ)。
const TIMESPEC: usize = 16;

/// 待ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wait {
    /// 待たない。
    Not,
    /// この時刻まで。
    Until(Instant),
    /// 限りなし。
    Forever,
}

/// 待つミリ秒 (負なら限りなし) のナノ秒。
///
/// # 契約
/// - 後: 負なら `None` @test(polling_matches_linux)
pub(super) fn milliseconds(timeout: u32) -> Option<u64> {
    u64::try_from(timeout.cast_signed()).ok().map(|millis| millis.saturating_mul(MILLISECOND))
}

/// timespec の並び `bytes` の秒と、符号なしで読んだナノ秒。
///
/// # 契約
/// - 拒む: 長さが 16 でなければ `None`
/// - 後: 秒とナノ秒 @test(sake-linux::arm64 arm64::programs_end_like_linux)
fn timespec(bytes: &[u8]) -> Option<(i64, u64)> {
    let (seconds, nanos) = bytes.split_first_chunk::<8>()?;
    Some((i64::from_le_bytes(*seconds), u64::from_le_bytes(*nanos.as_array()?)))
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// poll(2)。`at` は `count` 個の pollfd、`timeout` は待つミリ秒 (負なら限りなし)。
    ///
    /// # 契約
    /// - 拒む: [`Service::watch`] が断ればその理由
    /// - 後: 何かが起きるか時間が過ぎるまで待ち、起きたことを書いて、起きた記述子の数を返す @test(polling_matches_linux) @test(polling_waits_for_the_input)
    /// - 失敗: 変えうる self.host, self.input, self.memory — 待った後で断る
    #[flux_rs::spec(fn(&mut Self, u64, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn poll(&mut self, at: u64, count: u32, timeout: u32) -> Result<u64, Failure> {
        let wait = self.patience(milliseconds(timeout));
        self.watch(at, count, wait)
    }

    /// ppoll(2)。`timeout` は待つ時間の番地 (0 なら限りなし)、`mask` は待つ間に止めるシグナルの番地 (0 なら替えない)。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、時間が負か 1 秒以上のナノ秒を持つか、止めるシグナルの並びの長さが 8 でなければ EINVAL、[`Service::watch`] が断ればその理由
    /// - 後: [`Service::poll`] と同じ。待つ時間が 0 でなければ、残りの時間を `timeout` へ書く (書けなくても断らない)。待つ間は `mask` のシグナルを止める @test(sake-linux::arm64 arm64::programs_end_like_linux)
    /// - 失敗: 変えうる self.host, self.input, self.memory, self.signals — 待った後で断る
    #[flux_rs::spec(fn(&mut Self, u64, u32, u64, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn poll_for(&mut self, at: u64, count: u32, timeout: u64, mask: u64, len: u64) -> Result<u64, Failure> {
        let limit = match self.given(timeout, TIMESPEC)? {
            None => None,
            Some(bytes) => Some(time::wait(timespec(&bytes).ok_or(Errno::Invalid)?)?),
        };
        let mask = self.waiting_mask(mask, len)?;
        // 数え切れない時間 (584 年) は、限りなしと同じ。
        let limit = limit.and_then(|(seconds, nanos)| seconds.checked_mul(SECOND).and_then(|whole| whole.checked_add(nanos)));
        let wait = self.patience(limit);
        let answer = self.under_mask(mask, |service| service.watch(at, count, wait));
        if let Wait::Until(until) = wait && matches!(answer, Ok(_) | Err(Failure::Errno(_))) {
            let left = until.nanos().saturating_sub(self.host.now().nanos());
            self.memory.copy_out(timeout, &le_bytes(&[left / SECOND, left % SECOND]))?;
        }
        answer
    }

    /// `at` の `count` 個の pollfd の、起きたことの欄を 0 にする (シグナルが中断した poll の答え)。
    pub(super) fn forget_events(&mut self, at: u64, count: u32) -> Result<(), End> {
        let mut field = at.wrapping_add(RETURNED);
        for _ in 0..count.min(DESCRIPTORS) {
            self.memory.copy_out(field, &[0, 0])?;
            field = field.wrapping_add(RECORD);
        }
        Ok(())
    }

    /// `len` バイトの、待つ間に止めるシグナルの並び (`mask` が 0 なら無し)。長さが 8 でなければ EINVAL、読めなければ EFAULT。
    pub(super) fn waiting_mask(&mut self, mask: u64, len: u64) -> Result<Option<[u8; 8]>, Failure> {
        if mask != 0 && len != SET {
            return Err(Errno::Invalid.into());
        }
        Ok(self.given(mask, 8)?.and_then(|bytes| bytes.as_array().copied()))
    }

    /// `mask` があれば、待つ間はそのシグナルを止めて `wait` する。
    pub(super) fn under_mask<F: FnOnce(&mut Self) -> Result<u64, Failure>>(&mut self, mask: Option<[u8; 8]>, wait: F) -> Result<u64, Failure> {
        if let Some(mask) = mask {
            self.signals.suspend(u64::from_le_bytes(mask));
        }
        let answer = wait(self);
        // (待ち続けるなら、届くシグナルは替えた並びで決まる)
        if !matches!(answer, Err(Failure::Waits(_))) {
            self.signals.unsuspend();
        }
        answer
    }

    /// `limit` ナノ秒 (無ければ限りなし) の待ち方。
    pub(super) fn patience(&mut self, limit: Option<u64>) -> Wait {
        if limit == Some(0) {
            return Wait::Not;
        }
        self.deadline(limit).map(Wait::Until).absent(Absent::Omitted, Wait::Forever)
    }

    /// `at` の `count` 個の pollfd のどれかに何かが起きるか、`wait` の時が過ぎるまで待つ。
    ///
    /// # 契約
    /// - 拒む: 数が上限を超えれば EINVAL、触れられない番地なら EFAULT、ホストが読めなければ `End::Host`。起きるはずの無いことを限りなく待つか、届いたバイトを読まずに入力の終わりを待てば扱わない使い方
    /// - 後: 起きたことを書いて、起きた記述子の数を返す @test(polling_matches_linux) @test(polling_waits_for_the_input)
    /// - 失敗: 変えうる self.host, self.input, self.memory — 待った後で断る
    #[flux_rs::spec(fn(&mut Self, u64, u32, Wait) -> Result<u64, Failure>)]
    fn watch(&mut self, at: u64, count: u32, wait: Wait) -> Result<u64, Failure> {
        if count > DESCRIPTORS {
            return Err(Errno::Invalid.into());
        }
        let mut table = vec![0u8; host_len(count).saturating_mul(8)];
        if self.memory.copy_in(at, &mut table)? < table.len() {
            return Err(Errno::BadAddress.into());
        }
        let asking: Vec<Asking> = table.as_chunks::<8>().0.iter().map(|&[d0, d1, d2, d3, e0, e1, _, _]| Asking { fd: i32::from_le_bytes([d0, d1, d2, d3]), events: u16::from_le_bytes([e0, e1]), selected: None }).collect();
        let (watched, arrival) = self.await_any(&asking, wait)?;
        let mut happened = 0u64;
        let mut field = at.wrapping_add(RETURNED);
        for each in watched {
            let returned = each.seen.returned(each.events, arrival);
            happened = happened.saturating_add(u64::from(returned != 0));
            if self.memory.copy_out(field, &returned.to_le_bytes())? < 2 {
                return Err(Errno::BadAddress.into());
            }
            field = field.wrapping_add(RECORD);
        }
        Ok(happened)
    }

    /// `asking` の記述子のどれかに何かが起きるか、`wait` の時が過ぎるまで待つ。答えは `asking` の順の様子と、標準入力の様子。
    ///
    /// # 契約
    /// - 拒む: [`Service::wait_for`] が断ればその理由
    /// - 後: 標準入力を見張る epoll は、待った後の様子を見直す @test(polling_matches_linux) @test(select_waits_like_linux)
    /// - 失敗: 変えうる self.host, self.input — 待った後で断る
    fn await_any(&mut self, asking: &[Asking], wait: Wait) -> Result<(Vec<Watched>, Arrival), Failure> {
        let mut watched = Vec::with_capacity(asking.len());
        // (標準入力を見張る epoll の場所。届けば、様子を見直す)
        let mut fed = Vec::new();
        for &Asking { fd, events, selected } in asking {
            if self.disk.files.is_epoll(fd) == Ok(true) && self.hear_for(fd)? {
                fed.push((watched.len(), fd));
            }
            watched.push(Watched { seen: self.seen(fd)?, events, selected });
        }
        // (その epoll が何も知らせないうちは、標準入力を読むのを待つのと同じ)
        let waiting = fed.iter().any(|&(at, _)| watched.get(at).is_some_and(|each| !each.woken(Arrival::Nothing)));
        if waiting && self.disk.fed.bits() == 0 {
            watched.push(Watched { seen: Seen::Input, events: READABLE, selected: None });
        }
        let arrival = self.wait_for(&watched, wait)?;
        watched.truncate(asking.len());
        for (at, fd) in fed {
            self.hear_for(fd)?;
            let seen = self.seen(fd)?;
            if let Some(each) = watched.get_mut(at) {
                each.seen = seen;
            }
        }
        Ok((watched, arrival))
    }

    /// 開いたものを指す記述子の、今の様子。
    fn seen_file(&self, fd: i32) -> Result<Seen, Failure> {
        if self.disk.files.is_epoll(fd).map_err(failure)? {
            let read = self.epoll_readable(fd)?;
            return Ok(Seen::File(Ready { read, write: false, ended: false, unread: false, banded: false, shut: false, urgent: false }));
        }
        let ready = self.disk.files.ready(fd).map_err(failure)?;
        Ok(if self.disk.files.counts(fd) { Seen::Counter(ready) } else { Seen::File(ready) })
    }

    /// 記述子 `fd` の指すものの、今の様子。
    ///
    /// # 契約
    /// - 拒む: 空きの分からないパイプなら扱わない使い方
    /// - 後: 負なら見ず、開いていなければ `Closed` @test(files_match_linux)
    fn seen(&self, fd: i32) -> Result<Seen, Failure> {
        if fd < 0 {
            return Ok(Seen::Skipped);
        }
        Ok(match self.disk.port(fd.cast_unsigned()) {
            Err(sake_files::Failure::Refused(_)) => Seen::Closed,
            Err(other) => return Err(failure(other)),
            Ok(Some(Port::Input)) => Seen::Input,
            Ok(Some(Port::Output(_))) => Seen::Output,
            Ok(None) => self.seen_file(fd)?,
        })
    }

    /// `watched` のどれかに何かが起きるか、`wait` の時が過ぎるまで待つ。他のプロセスがあるなら、今の様子だけを調べて、どちらでもなければ待つ。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`、届いたバイトを読まずに入力の終わりを待てば扱わない使い方。他のプロセスか、限りない記述子を待つなら待つ
    /// - 後: 待ち終えたときの標準入力の様子 (見ていなければ `Nothing`) @test(polling_waits_for_the_input) @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.host, self.input — 待った後で断る
    #[flux_rs::spec(fn(&mut Self, &[Watched], Wait) -> Result<Arrival, Failure>)]
    fn wait_for(&mut self, watched: &[Watched], wait: Wait) -> Result<Arrival, Failure> {
        let mut watches = false;
        let mut wanted = false;
        for each in watched {
            if each.seen == Seen::Input {
                watches = true;
                wanted |= each.events & READABLE != 0;
            }
        }
        let ready = watched.iter().any(|each| each.woken(Arrival::Nothing));
        let (limit, until) = match wait {
            Wait::Not => (Some(NOW), None),
            Wait::Until(_) | Wait::Forever if ready => (Some(NOW), None),
            Wait::Until(until) => (Some(Span::from_nanos(until.nanos().saturating_sub(self.host.now().nanos()))), Some(until)),
            Wait::Forever => (None, None),
        };
        let forever = Waits { case: Case::EndlessPoll, done: 0, until: None, input: false, opened: None, queued: 0 };
        // 他のプロセスがあれば、ホストでは待たない。
        let patient = self.others && limit != Some(NOW);
        let arrival = if watches {
            self.input.wait(if patient { Some(NOW) } else { limit }).map_err(|error| Failure::End(End::Host(error)))?
        } else {
            Arrival::Nothing
        };
        if arrival == Arrival::Bytes && limit != Some(NOW) && !wanted {
            return Err(Failure::Unsupported(Case::EndlessPoll));
        }
        let happened = watched.iter().any(|each| each.woken(arrival));
        if patient {
            let over = until.is_some_and(|until| self.host.now() >= until);
            return if happened || over { Ok(arrival) } else { Err(Failure::Waits(Waits { until, input: watches, ..forever })) };
        }
        if !watches && !happened {
            match until {
                Some(until) => self.host.sleep_until(until),
                None if limit != Some(NOW) => return Err(Failure::Waits(forever)),
                None => {}
            }
        }
        Ok(arrival)
    }
}
