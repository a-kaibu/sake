//! poll(2)。標準の入出力 (パイプ) のどれかが使えるまで待つ。

use sake::guest::host_len;
use sake::host::{Clock, Console, Control};
use sake_guestmem::region::Region;

use crate::calls::{Service, direction};
use crate::end::{Case, End, state};
use crate::errno::Errno;
use crate::input::{Arrival, Input, Span};
use crate::mman::{Direction, Failure};

/// 一度に見られる記述子の数 (RLIMIT_NOFILE の既定)。
const LIMIT: u32 = 1024;
/// pollfd のバイト数。
const RECORD: u32 = 8;
/// pollfd の中の、起きたことの欄の場所。
const RETURNED: u32 = 6;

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

impl<R: Region, H: Clock + Console + Control, I: Input> Service<'_, R, H, I> {
    /// poll(2)。`at` は `count` 個の pollfd、`timeout` は待つミリ秒 (負なら限りなし)。
    ///
    /// # 契約
    /// - 拒む: 数が上限を超えれば EINVAL、触れられない番地なら EFAULT、ホストが読めなければ `End::Host`。起きるはずの無いことを限りなく待つか、届いたバイトを読まずに入力の終わりを待てば扱わない使い方
    /// - 後: 何かが起きるか時間が過ぎるまで待ち、起きたことを書いて、起きた記述子の数を返す @test(polling_matches_linux) @test(polling_waits_for_the_input)
    /// - 変える: self.host, self.input, self.memory
    /// - 失敗: 変えうる self.host, self.input, self.memory — 待った後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn poll(&mut self, at: u32, count: u32, timeout: u32) -> Result<u32, Failure> {
        if count > LIMIT {
            return Err(Errno::Invalid.into());
        }
        let mut table = vec![0u8; host_len(count.wrapping_mul(RECORD))];
        if self.memory.copy_in(at, &mut table)? < table.len() {
            return Err(Errno::BadAddress.into());
        }
        let watched: Vec<Watched> = table.as_chunks::<8>().0.iter().map(|&[d0, d1, d2, d3, e0, e1, _, _]| Watched { descriptor: u32::from_le_bytes([d0, d1, d2, d3]), events: u16::from_le_bytes([e0, e1]) }).collect();
        let arrival = self.wait_for(&watched, timeout)?;
        let mut happened = 0u32;
        let mut field = at.wrapping_add(RETURNED);
        for each in watched {
            let returned = each.returned(arrival);
            happened = happened.saturating_add(u32::from(returned != 0));
            if self.memory.copy_out(field, &returned.to_le_bytes())? < 2 {
                return Err(Errno::BadAddress.into());
            }
            field = field.wrapping_add(RECORD);
        }
        Ok(happened)
    }

    /// `watched` のどれかに何かが起きるか、`timeout` ミリ秒 (負なら限りなし) が過ぎるまで待つ。
    ///
    /// # 契約
    /// - 拒む: ホストが読めなければ `End::Host`、いつまでも起きないことを待てば扱わない使い方
    /// - 後: 待ち終えたときの標準入力の様子 (見ていなければ `Nothing`) @test(polling_waits_for_the_input)
    /// - 変える: self.host, self.input
    /// - 失敗: 変えうる self.host, self.input — 待った後で断る
    ///
    /// 篩型で絞らない: 時間はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &[Watched], u32) -> Result<Arrival, Failure>)]
    fn wait_for(&mut self, watched: &[Watched], timeout: u32) -> Result<Arrival, Failure> {
        let ready = watched.iter().any(|each| each.returned(Arrival::Nothing) != 0);
        let limit = if ready { Some(NOW) } else { u64::try_from(timeout.cast_signed()).ok().map(|millis| Span::from_nanos(millis.saturating_mul(MILLISECOND))) };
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
                let until = self.host.now().checked_add(limit).ok_or(state("時計の終わりを越えて待つ"))?;
                self.host.sleep_until(until);
            }
            return Ok(Arrival::Nothing);
        }
        let arrival = self.input.wait(limit).map_err(|error| Failure::End(End::Host(error)))?;
        let unread = arrival == Arrival::Bytes && limit != Some(NOW) && !wanted;
        if unread { Err(Failure::Unsupported(Case::EndlessPoll)) } else { Ok(arrival) }
    }
}
