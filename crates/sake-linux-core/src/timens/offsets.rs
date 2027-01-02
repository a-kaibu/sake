//! 時刻の名前空間のずれと、`/proc/<番号>/timens_offsets` の読み書きの形。

use crate::errno::Errno;

/// 1 秒のナノ秒。
const SECOND: i64 = 1_000_000_000;
/// ずれを足した時刻の、秒の上限 (`KTIME_SEC_MAX / 2`)。
const LAST_SECOND: i64 = i64::MAX / SECOND / 2;

/// ずれを持つ時計。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    /// `CLOCK_MONOTONIC` とその形。
    Monotonic,
    /// `CLOCK_BOOTTIME` とその形。
    Boottime,
}

/// 番号 `id` の時計がずれを持つなら、その時計。`CLOCK_MONOTONIC`・`_RAW`・`_COARSE` と、`CLOCK_BOOTTIME`・`_ALARM`。
///
/// # 契約
/// - 後: 壁時計と CPU の時計は `None` @test(sake-linux-core timens::tests::only_monotonic_and_boot_clocks_are_shifted)
#[must_use]
pub const fn clock_of(id: u32) -> Option<Clock> {
    match id {
        1 | 4 | 6 => Some(Clock::Monotonic),
        7 | 9 => Some(Clock::Boottime),
        _ => None,
    }
}

/// 一つの時計のずれ (ナノ秒)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shift(i64);

impl Shift {
    /// 名前空間の中で見える、ホストの読み `host` の時刻。
    #[must_use]
    pub const fn seen(self, host: u64) -> u64 {
        host.saturating_add_signed(self.0)
    }

    /// 名前空間の中の時刻 `guest` の指す、ホストの読み。
    ///
    /// # 契約
    /// - 後: 起動より前は起動の時刻 @test(sake-linux-core timens::tests::a_shift_is_undone)
    #[must_use]
    pub const fn host(self, guest: u64) -> u64 {
        guest.saturating_add_signed(self.0.saturating_neg())
    }
}

/// 一つの名前空間のずれ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offsets {
    /// 単調な時計のずれ (ナノ秒)。
    pub monotonic: i64,
    /// 起動からの時計のずれ (ナノ秒)。
    pub boottime: i64,
}

impl Offsets {
    /// 時計 `clock` のずれ。
    #[must_use]
    pub const fn of(self, clock: Clock) -> Shift {
        Shift(match clock {
            Clock::Monotonic => self.monotonic,
            Clock::Boottime => self.boottime,
        })
    }

    /// `/proc/<番号>/timens_offsets` の内容。
    ///
    /// # 契約
    /// - 後: 秒は下へ丸め、ナノ秒は 0 以上の二行 @test(sake-linux-core timens::tests::offsets_are_listed_as_they_were_written)
    #[must_use]
    pub fn listed(self) -> Vec<u8> {
        let line = |name: &str, nanos: i64| format!("{name:<10} {:>10} {:>9}\n", nanos.div_euclid(SECOND), nanos.rem_euclid(SECOND));
        [line("monotonic", self.monotonic), line("boottime", self.boottime)].concat().into_bytes()
    }
}

/// 書かれた一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    /// 時計。
    pub clock: Clock,
    /// 秒。
    pub seconds: i64,
    /// ナノ秒 (1 秒未満)。
    pub nanos: i64,
}

/// `timens_offsets` への一度の書き込み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    /// 読んだ行 (二行まで)。
    pub lines: Vec<Written>,
    /// 書けたと答えるバイト数。三行目より後は読まない。
    pub consumed: usize,
}

/// 時計の名前として読む長さの上限。
const NAME: usize = 9;

/// Linux の `sscanf` の一つの欄を順に読む。
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    const fn skip_spaces(&mut self) {
        while let Some((first, rest)) = self.0.split_first() {
            if !(first.is_ascii_whitespace() || *first == 0x0b) {
                break;
            }
            self.0 = rest;
        }
    }

    /// `%9s`。
    fn word(&mut self) -> Result<&'a [u8], Errno> {
        self.skip_spaces();
        let mut length = 0;
        for byte in self.0.iter().take(NAME) {
            if byte.is_ascii_whitespace() || *byte == 0x0b {
                break;
            }
            length = usize::saturating_add(length, 1);
        }
        let (word, rest) = self.0.split_at_checked(length).ok_or(Errno::Invalid)?;
        self.0 = rest;
        Ok(word)
    }

    /// 符号の無い十進の数。数字が無ければ EINVAL。溢れは Linux と同じく折り返す。
    fn digits(&mut self) -> Result<u64, Errno> {
        let mut value = 0_u64;
        let mut read = false;
        while let Some((&first, rest)) = self.0.split_first() {
            if !first.is_ascii_digit() {
                break;
            }
            value = value.wrapping_mul(10).wrapping_add(u64::from(first.wrapping_sub(b'0')));
            self.0 = rest;
            read = true;
        }
        if read { Ok(value) } else { Err(Errno::Invalid) }
    }

    /// `%lld`。
    fn signed(&mut self) -> Result<i64, Errno> {
        self.skip_spaces();
        let negative = self.0.split_first().filter(|(first, _)| **first == b'-');
        if let Some((_, rest)) = negative {
            self.0 = rest;
            return Ok(0_i64.wrapping_sub_unsigned(self.digits()?));
        }
        Ok(0_i64.wrapping_add_unsigned(self.digits()?))
    }

    /// `%lu`。
    fn unsigned(&mut self) -> Result<u64, Errno> {
        self.skip_spaces();
        self.digits()
    }
}

fn line(text: &[u8]) -> Result<Written, Errno> {
    let mut fields = Fields(text);
    let name = fields.word()?;
    let seconds = fields.signed()?;
    let nanos = i64::try_from(fields.unsigned()?).map_err(|_| Errno::Invalid)?;
    let clock = match name {
        b"monotonic" | b"1" => Clock::Monotonic,
        b"boottime" | b"7" => Clock::Boottime,
        _ => return Err(Errno::Invalid),
    };
    if nanos >= SECOND { Err(Errno::Invalid) } else { Ok(Written { clock, seconds, nanos }) }
}

/// `timens_offsets` に書いた内容を読む。
///
/// # 契約
/// - 拒む: 読む二行までに、時計の名前か数の形が違う行や 1 秒以上のナノ秒があれば EINVAL
/// - 後: 二行まで読み、読んだ所までの長さを返す @test(sake-linux-core timens::tests::only_two_lines_are_read)
pub fn parse(text: &[u8]) -> Result<Write, Errno> {
    let mut lines = Vec::new();
    let mut rest = text;
    loop {
        let (first, after) = match rest.iter().position(|byte| *byte == b'\n') {
            Some(end) => (rest.get(..end).ok_or(Errno::Invalid)?, rest.get(end..).and_then(|tail| tail.get(1..)).filter(|after| !after.is_empty())),
            None => (rest, None),
        };
        lines.push(line(first)?);
        match after {
            Some(after) if lines.len() < 2 => rest = after,
            Some(after) => return Ok(Write { lines, consumed: text.len().saturating_sub(after.len()) }),
            None => return Ok(Write { lines, consumed: text.len() }),
        }
    }
}

/// ずれ `from` に `lines` を書いた後のずれ。`now` はホストの起動からの時間 (ナノ秒)。
///
/// # 契約
/// - 拒む: 秒が大きすぎるか、ずれを足した時刻が負か秒の上限を超えれば ERANGE
/// - 後: 書いた時計だけが替わる @test(sake-linux-core timens::tests::offsets_are_listed_as_they_were_written)
pub fn written(from: Offsets, lines: &[Written], now: u64) -> Result<Offsets, Errno> {
    let now = i64::try_from(now).map_err(|_| Errno::Range)?;
    let mut offsets = from;
    for &Written { clock, seconds, nanos } in lines {
        let whole = seconds.checked_mul(SECOND).and_then(|whole| whole.checked_add(nanos)).ok_or(Errno::Range)?;
        let then = whole.checked_add(now).ok_or(Errno::Range)?;
        if then < 0 || then / SECOND > LAST_SECOND {
            return Err(Errno::Range);
        }
        match clock {
            Clock::Monotonic => offsets.monotonic = whole,
            Clock::Boottime => offsets.boottime = whole,
        }
    }
    Ok(offsets)
}
