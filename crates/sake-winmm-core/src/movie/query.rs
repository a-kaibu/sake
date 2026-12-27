//! MCI の動画の装置への問い合わせ (MCI_SET の時間の単位、MCI_STATUS、MCI_WHERE、MCI_GETDEVCAPS) の答えの計算
//! (guest/mciset.golden)。

use sake_save::Save;

use kome::Duration;
use sake_mpeg1::Size;

use super::Movie;
use super::motion::Motion;

/// 位置と長さの単位 (MCI_SET_TIME_FORMAT)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum TimeFormat {
    /// MCI_FORMAT_FRAMES。開いた装置の単位。
    #[default]
    Frames,
    /// MCI_FORMAT_MILLISECONDS。
    Milliseconds,
}

/// MCI_SET_TIME_FORMAT の値の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked<T> {
    /// 答える。
    Answer(T),
    /// MCIERR_UNSUPPORTED_FUNCTION を返す。
    Unsupported,
    /// 測っていない。
    Unmeasured,
}

impl TimeFormat {
    /// MCI_SET_TIME_FORMAT の値から。
    ///
    /// # 契約
    /// - 後: 0 はミリ秒、3 はコマ。1・2・9・10 と知らない値は装置に無いで、8 (バイト) は測っていない @test(formats_follow_the_values)
    #[must_use]
    pub const fn of(value: u32) -> Asked<TimeFormat> {
        match value {
            0 => Asked::Answer(TimeFormat::Milliseconds),
            3 => Asked::Answer(TimeFormat::Frames),
            4..=8 => Asked::Unmeasured,
            _ => Asked::Unsupported,
        }
    }

    /// MCI_STATUS_TIME_FORMAT の値。
    ///
    /// # 契約
    /// - 後: [`TimeFormat::of`] が受ける値 @test(formats_follow_the_values)
    #[must_use]
    pub const fn value(self) -> u32 {
        match self {
            TimeFormat::Frames => 3,
            TimeFormat::Milliseconds => 0,
        }
    }
}

/// MCI_STATUS の項目の問い合わせ。
#[derive(Clone, Copy, Debug)]
pub struct Status<'a> {
    /// 動画。
    pub movie: &'a Movie,
    /// 再生の状態。
    pub motion: Motion,
    /// 動画の時刻。
    pub at: Duration,
    /// 位置と長さの単位。
    pub format: TimeFormat,
}

impl Status<'_> {
    /// 項目 `item` の値。
    ///
    /// # 契約
    /// - 拒む: 測っていない項目は `None`
    /// - 後: 長さ・位置は単位の値、トラックの数・媒体・準備・今のトラックは 1、状態と単位はそれぞれの値 @test(status_items_answer_as_measured)
    #[must_use]
    pub fn item(&self, item: u32) -> Option<u32> {
        let movie = self.movie;
        Some(match (item, self.format) {
            (1, TimeFormat::Frames) => movie.frames(),
            (1, TimeFormat::Milliseconds) => movie.milliseconds(),
            (2, TimeFormat::Frames) => movie.frame_at(self.at),
            (2, TimeFormat::Milliseconds) => movie.millisecond_at(self.at),
            (4, _) => self.motion.mode(),
            (6, _) => self.format.value(),
            (3 | 5 | 7 | 8, _) => 1,
            _ => return None,
        })
    }
}

/// MCI_GETDEVCAPS の項目 `item` の値。`sound` は動画に音があるか。
///
/// # 契約
/// - 拒む: 測っていない項目と、音の無い動画の MCI_GETDEVCAPS_HAS_AUDIO は測っていない
/// - 後: 10 から 12 は装置に無い @test(capabilities_answer_as_measured)
#[must_use]
pub const fn capability(item: u32, sound: bool) -> Asked<u32> {
    match item {
        1 | 7 | 9 => Asked::Answer(0),
        2 if sound => Asked::Answer(1),
        3 | 5 | 6 | 8 | 0x4001 | 0x4003 => Asked::Answer(1),
        4 => Asked::Answer(0x0208),
        10..=12 => Asked::Unsupported,
        _ => Asked::Unmeasured,
    }
}

/// MCI_WHERE の旗が、答える長方形 (元か行き先。MCI_WAIT はあってもよい) を指すか。
///
/// # 契約
/// - 後: MCI_DGV_WHERE_SOURCE か MCI_DGV_WHERE_DESTINATION のちょうど一つ @test(rectangles_follow_the_flags)
#[must_use]
pub const fn asks_a_rectangle(flags: u32) -> bool {
    matches!(flags & !0x0002, 0x0002_0000 | 0x0004_0000)
}

/// MCI_WHERE の長方形 (左、上、右、下)。
///
/// # 契約
/// - 後: (0, 0, 幅, 高さ) @test(rectangles_follow_the_flags)
#[must_use]
pub fn rectangle(size: Size) -> [u32; 4] {
    [0, 0, u32::from(size.width()), u32::from(size.height())]
}

#[cfg(test)]
mod tests;
