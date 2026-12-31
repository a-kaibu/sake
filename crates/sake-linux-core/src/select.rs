//! `select`・`pselect6` の引数の形と判断 (Linux 6.8 の fs/select.c)。三つの記述子の集合は `long` の幅の語を並べたビットの列で、
//! 読める・書ける・例外の順に並ぶ。

use core::time::Duration;

use crate::errno::Errno;
use crate::time;

/// 1 秒のマイクロ秒。
const MICROS: i64 = 1_000_000;
/// 読める集合に入る `poll` の旗 (`POLLIN_SET` のうち、待つことに書くもの: IN・RDNORM・RDBAND)。
const READ_WANTS: u16 = 0xC1;
/// 書ける集合に入る旗 (OUT・WRNORM・WRBAND)。
const WRITE_WANTS: u16 = 0x304;
/// 例外の集合に入る旗 (PRI)。
const EXCEPT_WANTS: u16 = 2;
/// 読める集合を満たす、起きたことの旗 (`POLLIN_SET`: 待つことに書く旗と HUP・ERR)。
const READ_HITS: u16 = READ_WANTS | 0x18;
/// 書ける集合を満たす旗 (`POLLOUT_SET`: 待つことに書く旗と ERR)。
const WRITE_HITS: u16 = WRITE_WANTS | 0x8;

/// 一つの記述子が入っている集合。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sets {
    /// 読める。
    pub read: bool,
    /// 書ける。
    pub write: bool,
    /// 例外。
    pub except: bool,
}

impl Sets {
    /// どれかに入っているか。
    ///
    /// # 契約
    /// - 後: 三つの集合のどれかに入っていれば真 @test(sake-linux-core select::tests::answers_are_among_the_asked)
    #[must_use]
    pub const fn any(self) -> bool {
        self.read || self.write || self.except
    }

    /// `poll` に渡す、待つこと。
    ///
    /// # 契約
    /// - 後: 入っている集合の旗だけ @test(sake-linux-core select::tests::answers_are_among_the_asked)
    #[must_use]
    pub const fn events(self) -> u16 {
        (if self.read { READ_WANTS } else { 0 }) | (if self.write { WRITE_WANTS } else { 0 }) | (if self.except { EXCEPT_WANTS } else { 0 })
    }

    /// 起きたこと `returned` が満たす、入っている集合。
    ///
    /// # 契約
    /// - 後: 入っている集合のうち、切断は読める、誤りは読めると書ける、優先のデータは例外を満たす @test(sake-linux-core select::tests::answers_are_among_the_asked)
    #[must_use]
    pub const fn answered(self, returned: u16) -> Sets {
        Sets { read: self.read && returned & READ_HITS != 0, write: self.write && returned & WRITE_HITS != 0, except: self.except && returned & EXCEPT_WANTS != 0 }
    }
}

/// `count` 個の記述子の集合のバイト数。`word` は `long` のバイト数。
///
/// # 契約
/// - 後: 語の単位に切り上げた、`count` ビットの入るバイト数 (`FDS_BYTES`) @test(sake-linux-core select::tests::sets_are_whole_words)
#[must_use]
pub fn length(count: u32, word: usize) -> usize {
    let word = word.max(1);
    let bits = word.saturating_mul(8);
    match usize::try_from(count) {
        Ok(count) => count.div_ceil(bits).saturating_mul(word),
        Err(core::num::TryFromIntError { .. }) => usize::MAX,
    }
}

/// 集合 `set` に記述子 `fd` があるか。
fn holds(set: &[u8], fd: u32) -> bool {
    let byte = usize::try_from(fd / 8).ok().and_then(|at| set.get(at));
    byte.is_some_and(|byte| byte & (1 << (fd % 8)) != 0)
}

/// 読んだ三つの集合 (読める・書ける・例外。渡されなければ空) の、`count` より下の番号の記述子と入っている集合。
///
/// # 契約
/// - 後: どれかの集合にある番号を、小さい順に一度ずつ @test(sake-linux-core select::tests::sets_read_back)
#[must_use]
pub fn asked(count: u32, [read, write, except]: [&[u8]; 3]) -> Vec<(u32, Sets)> {
    let mut list = Vec::new();
    for fd in 0..count {
        let sets = Sets { read: holds(read, fd), write: holds(write, fd), except: holds(except, fd) };
        if sets.any() {
            list.push((fd, sets));
        }
    }
    list
}

/// 書き戻す三つの集合と、立っているビットの数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answered {
    /// 読める・書ける・例外の順の集合。
    pub sets: [Vec<u8>; 3],
    /// 三つの集合のビットの数。
    pub count: u64,
}

/// `len` バイトの三つの集合に、`ready` の記述子と満たされた集合を立てる。
///
/// # 契約
/// - 後: 集合に入る番号のビットだけが立ち、数はその合計 @test(sake-linux-core select::tests::sets_read_back)
#[must_use]
pub fn answers(len: usize, ready: &[(u32, Sets)]) -> Answered {
    let mut sets = [vec![0u8; len], vec![0u8; len], vec![0u8; len]];
    let mut count = 0u64;
    for &(fd, hit) in ready {
        let at = usize::try_from(fd / 8).ok();
        for (set, set_has) in sets.iter_mut().zip([hit.read, hit.write, hit.except]) {
            if set_has && let Some(byte) = at.and_then(|at| set.get_mut(at)) {
                *byte |= 1 << (fd % 8);
                count = count.saturating_add(1);
            }
        }
    }
    Answered { sets, count }
}

/// 待つ時間の並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timeout {
    /// 32 ビットの `struct timeval` (秒とマイクロ秒)。i386 の `_newselect`。
    Micros32,
    /// 32 ビットの `struct timespec` (秒とナノ秒)。i386 の `pselect6`。
    Nanos32,
    /// 64 ビットの `struct __kernel_timespec`。i386 の `pselect6_time64` と 64 ビットの `pselect6`。
    Nanos64,
    /// 64 ビットの `struct timeval` (秒とマイクロ秒)。x86-64 の `select`。
    Micros64,
}

/// `bytes` を二つの符号つきの 32 ビット値として読む。
fn narrow(bytes: &[u8]) -> Option<(i64, i64)> {
    let (first, rest) = bytes.split_first_chunk::<4>()?;
    Some((i32::from_le_bytes(*first).into(), i32::from_le_bytes(*rest.first_chunk::<4>()?).into()))
}

impl Timeout {
    /// 並びのバイト数。
    ///
    /// # 契約
    /// - 後: 32 ビットの形は 8、64 ビットの形は 16 @test(sake-linux-core select::tests::times_read_back)
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Timeout::Micros32 | Timeout::Nanos32 => 8,
            Timeout::Nanos64 | Timeout::Micros64 => 16,
        }
    }

    /// `bytes` の待つ時間のナノ秒。`compat` は 32 ビットのプロセス (64 ビットの形のナノ秒の上の半分を見ない)。
    ///
    /// # 契約
    /// - 拒む: 短いか、時間が負か 1 秒以上のナノ秒 (timeval は秒へ繰り上げた後の負) なら EINVAL
    /// - 後: ナノ秒の数。64 ビットを超えれば最大の値 @test(sake-linux-core select::tests::times_read_back)
    ///
    /// # Errors
    ///
    /// 正しくない時間なら [`Errno::Invalid`]。
    pub fn nanos(self, bytes: &[u8], compat: bool) -> Result<u64, Errno> {
        let pair = match self {
            Timeout::Micros32 => {
                let (seconds, micros) = narrow(bytes).ok_or(Errno::Invalid)?;
                // (マイクロ秒の 1 秒以上は、秒へ繰り上げる)
                let seconds = seconds.saturating_add(micros / MICROS);
                (seconds, u64::try_from(micros % MICROS).map_err(|_| Errno::Invalid)?.saturating_mul(1_000))
            }
            Timeout::Nanos32 => {
                let (seconds, nanos) = narrow(bytes).ok_or(Errno::Invalid)?;
                (seconds, u64::try_from(nanos).map_err(|_| Errno::Invalid)?)
            }
            Timeout::Micros64 => {
                let (seconds, rest) = bytes.split_first_chunk::<8>().ok_or(Errno::Invalid)?;
                let micros = i64::from_le_bytes(*rest.first_chunk::<8>().ok_or(Errno::Invalid)?);
                // (マイクロ秒の 1 秒以上は、秒へ繰り上げる)
                let seconds = i64::from_le_bytes(*seconds).saturating_add(micros / MICROS);
                (seconds, u64::try_from(micros % MICROS).map_err(|_| Errno::Invalid)?.saturating_mul(1_000))
            }
            Timeout::Nanos64 => {
                let (seconds, rest) = bytes.split_first_chunk::<8>().ok_or(Errno::Invalid)?;
                let nanos = u64::from_le_bytes(*rest.first_chunk::<8>().ok_or(Errno::Invalid)?);
                (i64::from_le_bytes(*seconds), if compat { nanos & u64::from(u32::MAX) } else { nanos })
            }
        };
        time::span(pair)
    }

    /// 残りの時間 `left` ナノ秒の並び。
    ///
    /// # 契約
    /// - 後: 秒と、その中のマイクロ秒かナノ秒。32 ビットの形の秒は下の 32 ビット @test(sake-linux-core select::tests::times_read_back)
    #[must_use]
    pub fn remaining(self, left: u64) -> Vec<u8> {
        let left = Duration::from_nanos(left);
        let low = |value: u64| {
            let [a, b, c, d, ..] = value.to_le_bytes();
            [a, b, c, d]
        };
        match self {
            Timeout::Micros32 => [low(left.as_secs()), low(left.subsec_micros().into())].concat(),
            Timeout::Nanos32 => [low(left.as_secs()), low(left.subsec_nanos().into())].concat(),
            Timeout::Micros64 => [left.as_secs(), left.subsec_micros().into()].map(u64::to_le_bytes).concat(),
            Timeout::Nanos64 => [left.as_secs().to_le_bytes(), u64::from(left.subsec_nanos()).to_le_bytes()].concat(),
        }
    }
}

#[cfg(test)]
mod tests;
