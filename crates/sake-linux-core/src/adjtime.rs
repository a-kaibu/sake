//! 時計の調整の呼び出し (`adjtimex`・`clock_adjtime`) の判断と答え。
//!
//! sake の機械は時刻合わせ (NTP) を受けていないので、答えは起動したままの Linux のもの: 同期していない印が立ち、
//! 誤りの見積もりは上限で、呼び出しは TIME_ERROR を返す。

use crate::errno::Errno;

/// 呼び出しの答えの値 (TIME_ERROR: 時計は同期していない)。
pub const UNSYNCHRONIZED: u64 = 5;

/// 調整を頼む旗。
const ADJUST_TIME: u32 = 0x8000;
/// `ADJUST_TIME` と組で、一回だけのずれを扱う旗。
const SINGLE_SHOT: u32 = 0x0001;
/// `ADJUST_TIME` と組で、読むだけの旗。
const READ_ONLY: u32 = 0x2000;
/// 時刻を足す旗 (ADJ_SETOFFSET)。
const SET_OFFSET: u32 = 0x0100;

/// 状態の旗 (STA_UNSYNC)。
const STATUS: u64 = 0x40;
/// 誤りの見積もりの上限 (マイクロ秒)。
const MOST_ERROR: u64 = 16_000_000;
/// 周波数の調整の許される幅 (500 ppm を 16 ビット左へ)。
const TOLERANCE: u64 = 500 << 16;
/// 一刻みのマイクロ秒 (USER_HZ は 100)。
const TICK: u64 = 10_000;

/// 頼みの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 読むだけ。
    Read,
    /// 時計を変える (特権のある利用者)。
    Change,
}

/// 旗 `modes` の頼み。特権 (ユーザー 0) があれば `privileged`。
///
/// # 契約
/// - 拒む: 一回だけのずれの印の無い `ADJ_ADJTIME` は EINVAL、特権の無い利用者が変えるのは EPERM
/// - 後: 読むだけか、変えるか @test(sake-linux-core adjtime::tests::only_reading_needs_no_privilege)
pub const fn asked(modes: u32, privileged: bool) -> Result<Asked, Errno> {
    let reads = if modes & ADJUST_TIME != 0 {
        if modes & SINGLE_SHOT == 0 {
            return Err(Errno::Invalid);
        }
        modes & READ_ONLY != 0 && modes & SET_OFFSET == 0
    } else {
        modes == 0
    };
    match (reads, privileged) {
        (true, _) => Ok(Asked::Read),
        (false, true) => Ok(Asked::Change),
        (false, false) => Err(Errno::NotPermitted),
    }
}

/// `clock_adjtime` の時計 `clock` を調整できるか。
///
/// # 契約
/// - 拒む: 番号の無い時計は EINVAL、調整の無い時計は EOPNOTSUPP
/// - 後: 壁時計 (CLOCK_REALTIME) だけがよい @test(sake-linux-core adjtime::tests::only_the_wall_clock_is_adjustable)
pub const fn adjustable(clock: u32) -> Result<(), Errno> {
    match clock {
        0 => Ok(()),
        // (CPU の時間の時計の番号は、上のビットが立つ。下の 3 ビットが 3 のものは記述子の指す時計)
        1..=9 | 11 | 0x8000_0000.. if clock & 7 != 3 || clock < 0x8000_0000 => Err(Errno::NotSupported),
        _ => Err(Errno::Invalid),
    }
}

/// 構造体の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// 32 ビットの `long` の形 (`old_timex32`)。128 バイト。
    Narrow,
    /// 64 ビットの欄の形 (`__kernel_timex`)。208 バイト。
    Wide,
}

impl Layout {
    /// 構造体のバイト数。
    #[must_use]
    pub const fn size(self) -> usize {
        match self {
            Layout::Narrow => 128,
            Layout::Wide => 208,
        }
    }
}

/// 今の時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    /// 1970 年からの秒。
    pub seconds: u64,
    /// 秒より下のマイクロ秒。
    pub microseconds: u64,
}

/// 一つの欄の位置と中身。
struct Field {
    narrow: usize,
    wide: usize,
    value: u64,
}

/// 読んだ構造体 `record` に、今の時刻 `now` と時計の様子を書いた答え。
///
/// `Narrow` は知らない欄を 0 にし、`Wide` は詰め物と予備の欄を読んだままにする。`modes` は読んだまま。
///
/// # 契約
/// - 前: `record` の長さは `layout.size()` @caller
/// - 後: 欄は同期していない時計の様子 @test(sake-linux-core adjtime::tests::the_record_describes_an_unsynchronized_clock)
pub fn answer(layout: Layout, record: &mut [u8], now: Now) {
    if layout == Layout::Narrow {
        for byte in record.iter_mut().skip(4) {
            *byte = 0;
        }
    }
    // (`int` の欄は 4 バイト、`long` の欄は形の幅)
    let longs = [
        Field { narrow: 4, wide: 8, value: 0 },
        Field { narrow: 8, wide: 16, value: 0 },
        Field { narrow: 12, wide: 24, value: MOST_ERROR },
        Field { narrow: 16, wide: 32, value: MOST_ERROR },
        Field { narrow: 24, wide: 48, value: 2 },
        Field { narrow: 28, wide: 56, value: 1 },
        Field { narrow: 32, wide: 64, value: TOLERANCE },
        Field { narrow: 36, wide: 72, value: now.seconds },
        Field { narrow: 40, wide: 80, value: now.microseconds },
        Field { narrow: 44, wide: 88, value: TICK },
        Field { narrow: 48, wide: 96, value: 0 },
        Field { narrow: 52, wide: 104, value: 0 },
        Field { narrow: 60, wide: 120, value: 0 },
        Field { narrow: 64, wide: 128, value: 0 },
        Field { narrow: 68, wide: 136, value: 0 },
        Field { narrow: 72, wide: 144, value: 0 },
        Field { narrow: 76, wide: 152, value: 0 },
    ];
    for field in longs {
        let (at, width) = match layout {
            Layout::Narrow => (field.narrow, 4),
            Layout::Wide => (field.wide, 8),
        };
        put(record, at, width, field.value);
    }
    for field in [Field { narrow: 20, wide: 40, value: STATUS }, Field { narrow: 56, wide: 112, value: 0 }, Field { narrow: 80, wide: 160, value: 0 }] {
        let at = match layout {
            Layout::Narrow => field.narrow,
            Layout::Wide => field.wide,
        };
        put(record, at, 4, field.value);
    }
}

/// `record` の `at` からの `width` バイトに、`value` の下の桁から書く。
fn put(record: &mut [u8], at: usize, width: usize, value: u64) {
    for (to, from) in record.iter_mut().skip(at).take(width).zip(value.to_le_bytes()) {
        *to = from;
    }
}

#[cfg(test)]
mod tests;
