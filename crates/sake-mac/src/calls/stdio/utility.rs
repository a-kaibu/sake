//! 時刻と眠り、シグナルの集まり、小文字、`strerror_r`、`madvise`、実行ファイルの道。規則は `sake-mac-core` が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_geom::Span;
use sake_guestmem::region::Region;
use sake_mac_core::advice::{self, Answer, Call};
use sake_mac_core::message::{copied, message};
use sake_mac_core::time::{self, Timespec};
use sake_mac_core::{ctype, handling};
use sake_mem::guest::len64;
use sake_process::input::Input;

use super::super::{Service, Stop};
use super::Done;
use sake_process::space::PAGE_BYTES;
use crate::end::Case;

/// `int` の -1。
const FAILED_INT: u64 = 0xFFFF_FFFF;
/// システムコールの失敗の -1。
const FAILED: u64 = u64::MAX;
const INVALID: u8 = 22;
/// `CLOCK_REALTIME`・`CLOCK_MONOTONIC_RAW`・`CLOCK_MONOTONIC`・`CLOCK_UPTIME_RAW`。
const REALTIME: u32 = 0;
const MONOTONIC_RAW: u32 = 4;
const MONOTONIC: u32 = 6;
const UPTIME_RAW: u32 = 8;
/// どの時計でもないと測った番号。
const NO_CLOCK: u32 = 999;
/// ナノ秒で数えた 1 秒。
const SECOND: u64 = 1_000_000_000;

/// 下の 32 ビットを `int` として読む。
const fn int(value: u64) -> i32 {
    sake_num::low_word(value).cast_signed()
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `int` を返す関数の、errno を残す失敗。
    fn failed(&mut self, error: u8) -> Result<u64, Stop> {
        self.set_errno(error).map(|()| FAILED_INT)
    }

    fn word_at(&mut self, at: u64) -> Result<u32, Stop> {
        let held = self.take(at, 4)?;
        let &[a, b, c, d] = held.as_slice() else { return Err(Stop::Unmeasured(Case::Address)) };
        Ok(u32::from_le_bytes([a, b, c, d]))
    }

    /// `clock_gettime(clock, timespec)`。
    pub(super) fn clock_time(&mut self, clock: u64, at: u64) -> Result<u64, Stop> {
        let (seconds, nanoseconds) = match sake_num::low_word(clock) {
            REALTIME => {
                let now = self.moment();
                (now.seconds, u64::from(now.microseconds).saturating_mul(1000))
            }
            MONOTONIC_RAW | MONOTONIC | UPTIME_RAW => {
                let up = self.uptime();
                (up / SECOND, up % SECOND)
            }
            NO_CLOCK => return self.failed(INVALID),
            _ => return Err(Stop::Unmeasured(Case::Command)),
        };
        self.store(at, &[seconds.to_le_bytes(), nanoseconds.to_le_bytes()].concat())?;
        Ok(0)
    }

    /// `nanosleep(request, remaining)`。起きる時刻はスレッドが覚え、その時刻まで同じ呼び出しを繰り返す。
    pub(super) fn slept(&mut self, request: u64) -> Result<Done, Stop> {
        let until = if let Some(until) = self.libc.local.sleeping {
            until
        } else {
            let held = self.take(request, 16)?;
            if held.len() < 16 {
                return Err(Stop::Unmeasured(Case::Address));
            }
            let seconds = i64::from_le_bytes(sake_num::field(&held, 0));
            let nanoseconds = i64::from_le_bytes(sake_num::field(&held, 8));
            let Some(length) = time::asleep(Timespec { seconds, nanoseconds }) else { return self.failed(INVALID).map(Done::Value) };
            self.uptime().saturating_add(length)
        };
        if self.uptime() >= until {
            self.libc.local.sleeping = None;
            return Ok(Done::Value(0));
        }
        self.libc.local.sleeping = Some(until);
        Ok(Done::Until(until))
    }

    /// `sigemptyset(set)`。
    pub(super) fn set_emptied(&mut self, at: u64) -> Result<u64, Stop> {
        self.store(at, &0_u32.to_le_bytes())?;
        Ok(0)
    }

    /// `sigaddset(set, signo)`。
    pub(super) fn set_added(&mut self, at: u64, signo: u64) -> Result<u64, Stop> {
        let set = self.word_at(at)?;
        match handling::added(set, int(signo)) {
            Ok(set) => {
                self.store(at, &set.to_le_bytes())?;
                Ok(0)
            }
            Err(error) => self.failed(error),
        }
    }

    /// `__tolower(c)`。地域は C だけ (`setlocale` が他を受けない)。
    pub(super) fn lower(value: u64) -> u64 {
        u64::from(ctype::lowered(int(value)).cast_unsigned())
    }

    /// `__toupper(c)`。
    pub(super) fn upper(value: u64) -> u64 {
        u64::from(ctype::raised(int(value)).cast_unsigned())
    }

    /// `strerror_r(number, buffer, length)`。
    pub(super) fn described_into(&mut self, number: u64, at: u64, length: u64) -> Result<u64, Stop> {
        let length = usize::try_from(length).map_err(|_| Stop::Unmeasured(Case::Address))?;
        let copied = copied(&message(int(number)), length).ok_or(Stop::Unmeasured(Case::Format))?;
        self.store(at, &copied.bytes)?;
        Ok(u64::from(copied.answer))
    }

    /// `madvise` と `posix_madvise`。
    pub(super) fn advised(&mut self, call: Call, at: u64, len: u64, advice: u64) -> Result<u64, Stop> {
        let error = match advice::answer(call, int(advice)) {
            Answer::Accepted => self.memory.advisable(Span { start: at, len })?,
            Answer::Zeroes => self.zeroed_pages(Span { start: at, len })?,
            Answer::Refused(error) => Some(error),
            Answer::Unmeasured => return Err(Stop::Unmeasured(Case::Flags)),
        };
        match error {
            None => Ok(0),
            Some(error) => self.set_errno(error).map(|()| FAILED),
        }
    }

    /// `MADV_ZERO`: 範囲に掛かる頁を 0 にする。断る範囲は他の助言と同じ。
    fn zeroed_pages(&mut self, range: Span<u64>) -> Result<Option<u8>, Stop> {
        let refused = self.memory.advisable(range)?;
        if refused.is_none() && range.len > 0 {
            let start = range.start & !PAGE_BYTES.wrapping_sub(1);
            let end = range.start.saturating_add(range.len).next_multiple_of(PAGE_BYTES);
            self.clear(start, end.saturating_sub(start))?;
        }
        Ok(refused)
    }

    /// `_NSGetExecutablePath(buffer, &size)`。足りなければ要る大きさを残して -1。
    pub(super) fn executable_path(&mut self, buffer: u64, size: u64) -> Result<u64, Stop> {
        let room = u64::from(self.word_at(size)?);
        let mut path = self.libc.executable.clone();
        path.push(0);
        if len64(path.len()) > room {
            let needed = u32::try_from(path.len()).map_err(|_| Stop::Unmeasured(Case::Address))?;
            self.store(size, &needed.to_le_bytes())?;
            return Ok(FAILED_INT);
        }
        self.store(buffer, &path)?;
        Ok(0)
    }
}
