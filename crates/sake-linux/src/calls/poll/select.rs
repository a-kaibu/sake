//! `_newselect` と `pselect6`。集合の記述子のどれかが使えるまで待つ。

use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::host_len;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_cpu::alu::low32;
use sake_linux_core::select::{self, Sets, Timeout};

use crate::abi::Abi;
use crate::calls::Service;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

use super::Wait;
use super::seen::{Asking, Seen};

/// 三つの集合の番地と、読み書きするバイト数。
#[derive(Clone, Copy)]
struct Place {
    at: [u64; 3],
    len: usize,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `select`。引数は記述子の数、読める・書ける・例外の集合、待つ時間の番地 (0 なら限りなし)、`pselect6` は止めるシグナルの
    /// 番地と長さの組の番地。`form` は待つ時間の並びの形。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、時間・数・止めるシグナルの並びの長さが正しくなければ EINVAL、開いていない記述子が
    ///   集合にあれば EBADF
    /// - 後: 何かが起きるか時間が過ぎるまで待ち、使える記述子のビットだけを残して、その数を返す。待つ時間が 0 でなければ、
    ///   残りの時間を書く (書けなくても断らない) @test(select_waits_like_linux)
    /// - 失敗: 変えうる self.host, self.input, self.memory, self.signals — 待った後で断る
    pub(in crate::calls) fn select(&mut self, form: Timeout, [count, read, write, except, timeout, signals]: [u64; 6]) -> Result<u64, Failure> {
        let limit = match self.given(timeout, form.size())? {
            None => None,
            Some(bytes) => Some(form.nanos(&bytes, self.abi == Abi::I386)?),
        };
        // (`_newselect` には、止めるシグナルの引数が無い)
        let mask = if matches!(form, Timeout::Micros32 | Timeout::Micros64) { None } else { self.selecting_mask(signals)? };
        let wait = self.patience(limit);
        let count = u32::try_from(low32(count).cast_signed()).map_err(|_| Errno::Invalid)?.min(self.disk.files.table_size());
        let place = Place { at: [read, write, except], len: select::length(count, self.abi.word()) };
        let answer = self.under_mask(mask, |service| service.selected(count, place, wait));
        if let Wait::Until(until) = wait && matches!(answer, Ok(_) | Err(Failure::Errno(_))) {
            let left = until.nanos().saturating_sub(self.host.now().nanos());
            self.memory.copy_out(timeout, &form.remaining(left))?;
        }
        answer
    }

    /// `at` の、止めるシグナルの並びの番地と長さの組 (`at` が 0 なら無し)。
    fn selecting_mask(&mut self, at: u64) -> Result<Option<[u8; 8]>, Failure> {
        let word = self.abi.word();
        let Some(pair) = self.given(at, word.saturating_mul(2))? else { return Ok(None) };
        let (mask, len) = pair.split_at_checked(word).ok_or(Errno::BadAddress)?;
        let long = |bytes: &[u8]| bytes.iter().rev().fold(0u64, |value, &byte| (value << 8) | u64::from(byte));
        self.waiting_mask(long(mask), long(len))
    }

    /// `place` の三つの集合の、`count` より下の記述子を待つ。
    fn selected(&mut self, count: u32, place: Place, wait: Wait) -> Result<u64, Failure> {
        let mut sets = [Vec::new(), Vec::new(), Vec::new()];
        for (set, at) in sets.iter_mut().zip(place.at) {
            *set = self.given(at, place.len)?.absent(Absent::Omitted, Vec::new());
        }
        let [read, write, except] = &sets;
        let asked = select::asked(count, [read, write, except]);
        let mut asking = Vec::with_capacity(host_len(count));
        for &(number, sets) in &asked {
            let fd = i32::try_from(number).map_err(|_| Errno::BadDescriptor)?;
            if self.seen(fd)? == Seen::Closed {
                return Err(Errno::BadDescriptor.into());
            }
            asking.push(Asking { fd, events: sets.events(), selected: Some(sets) });
        }
        let (watched, arrival) = self.await_any(&asking, wait)?;
        let ready: Vec<(u32, Sets)> = asked.iter().zip(watched).map(|(&(fd, sets), each)| (fd, sets.answered(each.seen.returned(each.events, arrival)))).collect();
        let answered = select::answers(place.len, &ready);
        for (set, at) in answered.sets.iter().zip(place.at) {
            if at != 0 && self.memory.copy_out(at, set)? < set.len() {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(answered.count)
    }
}
