//! poll(2) と ppoll(2)。標準の入出力 (パイプ) のどれかが使えるまで待つ。

use sake::guest::{host_len, le_bytes};
use sake::host::{Clock, Console, Control};
use sake_guestmem::region::Region;

use crate::calls::signal::SET;
use crate::calls::{Service, direction};
use crate::end::{Case, End};
use crate::errno::Errno;
use crate::input::{Arrival, Input, Span};
use crate::mman::{Direction, Failure};

/// 一度に見られる記述子の数 (RLIMIT_NOFILE の既定)。
const LIMIT: u32 = 1024;
/// pollfd のバイト数。
const RECORD: u64 = 8;
/// pollfd の中の、起きたことの欄の場所。
const RETURNED: u64 = 6;

/// 読める (POLLIN と POLLRDNORM)。
const READABLE: u16 = 0x41;
/// 書ける (POLLOUT と POLLWRNORM)。
const WRITABLE: u16 = 0x104;
/// 相手が閉じた (POLLHUP)。
const HUNG_UP: u16 = 0x10;
/// 開いていない記述子 (POLLNVAL)。
const NOT_OPEN: u16 = 0x20;

/// 待たない。
const NOW: Span = Span::from_nanos(0);
/// 1 ミリ秒のナノ秒。
const MILLISECOND: u64 = 1_000_000;
/// 1 秒のナノ秒。
const SECOND: u64 = 1_000_000_000;
/// timespec のバイト数 (秒とナノ秒が 64 ビットずつ)。
const TIMESPEC: usize = 16;

/// 見る記述子の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Watched {
    descriptor: u32,
    /// 待つこと。
    events: u16,
}

impl Watched {
    /// 起きていること。`arrival` は標準入力の様子。
    ///
    /// # 契約
    /// - 後: 負の記述子なら無し、開いていなければ NVAL、書く端なら待つうちの書ける旗、読む端は届いていれば待つうちの読める旗、終わっていれば HUP @test(polling_matches_linux)
    ///
    /// 篩型で絞らない: 旗の組だけを返す
    #[flux_rs::spec(fn(Self, Arrival) -> u16)]
    const fn returned(self, arrival: Arrival) -> u16 {
        if self.descriptor.cast_signed() < 0 {
            return 0;
        }
        match direction(self.descriptor) {
            None => NOT_OPEN,
            Some(Direction::Write) => self.events & WRITABLE,
            Some(Direction::Read) => match arrival {
                Arrival::Bytes => self.events & READABLE,
                Arrival::Ended => HUNG_UP,
                Arrival::Nothing => 0,
            },
        }
    }
}

/// timespec の並び `bytes` の秒とナノ秒。
///
/// # 契約
/// - 拒む: 長さが違うか、負か、ナノ秒が 1 秒以上なら `None` @test(sake-linux::arm64 arm64::programs_end_like_linux)
/// - 後: 秒とナノ秒
#[flux_rs::spec(fn(&[u8]) -> Option<(u64, u64)>)]
fn duration(bytes: &[u8]) -> Option<(u64, u64)> {
    let (seconds, nanos) = bytes.split_first_chunk::<8>()?;
    let seconds = i64::from_le_bytes(*seconds);
    let nanos = i64::from_le_bytes(*nanos.as_array()?);
    let (seconds, nanos) = (u64::try_from(seconds).ok()?, u64::try_from(nanos).ok()?);
    if nanos < SECOND { Some((seconds, nanos)) } else { None }
}

impl<R: Region, H: Clock + Console + Control, I: Input> Service<'_, R, H, I> {
    /// poll(2)。`at` は `count` 個の pollfd、`timeout` は待つミリ秒 (負なら限りなし)。
    ///
    /// # 契約
    /// - 拒む: [`Service::watch`] が断ればその理由
    /// - 後: 何かが起きるか時間が過ぎるまで待ち、起きたことを書いて、起きた記述子の数を返す @test(polling_matches_linux) @test(polling_waits_for_the_input)
    /// - 変える: self.host, self.input, self.memory
    /// - 失敗: 変えうる self.host, self.input, self.memory — 待った後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn poll(&mut self, at: u64, count: u32, timeout: u32) -> Result<u64, Failure> {
        let limit = u64::try_from(timeout.cast_signed()).ok().map(|millis| Span::from_nanos(millis.saturating_mul(MILLISECOND)));
        self.watch(at, count, limit)
    }

    /// ppoll(2)。`timeout` は待つ時間の番地 (0 なら限りなし)、`mask` は待つ間に止めるシグナルの番地 (0 なら替えない)。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、時間が負か 1 秒以上のナノ秒を持つか、止めるシグナルの並びの長さが 8 でなければ EINVAL、[`Service::watch`] が断ればその理由
    /// - 後: [`Service::poll`] と同じ。待つ時間が 0 でなければ、残りの時間を `timeout` へ書く (書けなくても断らない)。外から届くシグナルは無いので、`mask` は読むだけ @test(sake-linux::arm64 arm64::programs_end_like_linux)
    /// - 変える: self.host, self.input, self.memory
    /// - 失敗: 変えうる self.host, self.input, self.memory — 待った後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u32, u64, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn poll_for(&mut self, at: u64, count: u32, timeout: u64, mask: u64, len: u64) -> Result<u64, Failure> {
        let limit = match self.given(timeout, TIMESPEC)? {
            None => None,
            Some(bytes) => Some(duration(&bytes).ok_or(Errno::Invalid)?),
        };
        if mask != 0 && len != SET {
            return Err(Errno::Invalid.into());
        }
        self.given(mask, 8)?;
        let started = self.host.now();
        // 数え切れない時間 (584 年) は、限りなしと同じ。
        let limit = limit.map(|(seconds, nanos)| seconds.checked_mul(SECOND).and_then(|whole| whole.checked_add(nanos)));
        let answer = self.watch(at, count, limit.flatten().map(Span::from_nanos));
        if let Some(Some(limit)) = limit && limit != 0 && matches!(answer, Ok(_) | Err(Failure::Errno(_))) {
            let left = limit.saturating_sub(self.host.now().nanos().saturating_sub(started.nanos()));
            self.memory.copy_out(timeout, &le_bytes(&[left / SECOND, left % SECOND]))?;
        }
        answer
    }

    /// `at` の `count` 個の pollfd のどれかに何かが起きるか、`limit` (無ければ限りなし) が過ぎるまで待つ。
    ///
    /// # 契約
    /// - 拒む: 数が上限を超えれば EINVAL、触れられない番地なら EFAULT、ホストが読めなければ `End::Host`。起きるはずの無いことを限りなく待つか、届いたバイトを読まずに入力の終わりを待てば扱わない使い方
    /// - 後: 起きたことを書いて、起きた記述子の数を返す @test(polling_matches_linux) @test(polling_waits_for_the_input)
    /// - 変える: self.host, self.input, self.memory
    /// - 失敗: 変えうる self.host, self.input, self.memory — 待った後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u32, Option<Span>) -> Result<u64, Failure>)]
    fn watch(&mut self, at: u64, count: u32, limit: Option<Span>) -> Result<u64, Failure> {
        if count > LIMIT {
            return Err(Errno::Invalid.into());
        }
        let mut table = vec![0u8; host_len(count).saturating_mul(8)];
        if self.memory.copy_in(at, &mut table)? < table.len() {
            return Err(Errno::BadAddress.into());
        }
        let watched: Vec<Watched> = table.as_chunks::<8>().0.iter().map(|&[d0, d1, d2, d3, e0, e1, _, _]| Watched { descriptor: u32::from_le_bytes([d0, d1, d2, d3]), events: u16::from_le_bytes([e0, e1]) }).collect();
        let arrival = self.wait_for(&watched, limit)?;
        let mut happened = 0u64;
        let mut field = at.wrapping_add(RETURNED);
        for each in watched {
            let returned = each.returned(arrival);
            happened = happened.saturating_add(u64::from(returned != 0));
            if self.memory.copy_out(field, &returned.to_le_bytes())? < 2 {
                return Err(Errno::BadAddress.into());
            }
            field = field.wrapping_add(RECORD);
        }
        Ok(happened)
    }

    /// `watched` のどれかに何かが起きるか、`limit` (無ければ限りなし) が過ぎるまで待つ。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`、いつまでも起きないことを待てば扱わない使い方
    /// - 後: 待ち終えたときの標準入力の様子 (見ていなければ `Nothing`) @test(polling_waits_for_the_input)
    /// - 変える: self.host, self.input
    /// - 失敗: 変えうる self.host, self.input — 待った後で断る
    ///
    /// 篩型で絞らない: 時間はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &[Watched], Option<Span>) -> Result<Arrival, Failure>)]
    fn wait_for(&mut self, watched: &[Watched], limit: Option<Span>) -> Result<Arrival, Failure> {
        let ready = watched.iter().any(|each| each.returned(Arrival::Nothing) != 0);
        let limit = if ready { Some(NOW) } else { limit };
        let mut watches = false;
        let mut wanted = false;
        for each in watched {
            if matches!(direction(each.descriptor), Some(Direction::Read)) {
                watches = true;
                wanted |= each.events & READABLE != 0;
            }
        }
        if !watches {
            let Some(limit) = limit else { return Err(Failure::Unsupported(Case::EndlessPoll)) };
            if limit != NOW {
                // 時計の終わりを越える時刻は来ない。
                let Some(until) = self.host.now().checked_add(limit) else { return Err(Failure::Unsupported(Case::EndlessPoll)) };
                self.host.sleep_until(until);
            }
            return Ok(Arrival::Nothing);
        }
        let arrival = self.input.wait(limit).map_err(|error| Failure::End(End::Host(error)))?;
        let unread = arrival == Arrival::Bytes && limit != Some(NOW) && !wanted;
        if unread { Err(Failure::Unsupported(Case::EndlessPoll)) } else { Ok(arrival) }
    }
}
