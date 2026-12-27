//! IAudioClient::Initialize の共有モードの旗・周期・長さのうち、どれを受けるか。
//!
//! Windows 実機 (guest/wasapiflags.golden) で測った。

use super::convert::Quality;

/// AUDCLNT_STREAMFLAGS_EVENTCALLBACK。
const EVENT_CALLBACK: u32 = 0x0004_0000;
/// AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM。
const AUTO_CONVERT: u32 = 0x8000_0000;
/// AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY (AUTOCONVERTPCM と合わせてだけ受ける)。
const SOURCE_QUALITY: u32 = 0x0800_0000;
/// 単独でも組み合わせても、流れの形を変えずに受ける旗 (NOPERSIST と AUDCLNT_SESSIONFLAGS_* を含む)。
const PLAIN: u32 = 0x0000_0004 | EVENT_CALLBACK | 0x0008_0000 | 0x0020_0000 | 0x0100_0000 | 0x0200_0000 | 0x0400_0000 | 0x1000_0000 | 0x2000_0000 | 0x4000_0000 | AUTO_CONVERT;
/// AUDCLNT_E_INVALID_STREAM_FLAG。
const INVALID_STREAM_FLAG: u32 = 0x8889_0021;
/// E_INVALIDARG。
const INVALID_ARGUMENT: u32 = 0x8007_0057;
/// 測った最も長い周期 (100 ナノ秒の数。1 秒)。
const LONGEST_PERIOD: u64 = 10_000_000;

/// 旗の受け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flagged {
    /// 受ける。
    Accepted {
        /// 装置の周期ごとにイベントで知らせる。
        evented: bool,
        /// 混ぜる形式と違う形式も受けて変換するなら、その質。
        converting: Option<Quality>,
    },
    /// この返り値で断る。
    Refused(u32),
    /// 測っていない旗か組み合わせ。
    Unmeasured,
}

/// 共有モードの旗 `flags` の受け方。
///
/// # 契約
/// - 後: 流れの形を変えない旗の組は受け (SRC_DEFAULT_QUALITY は AUTOCONVERTPCM と合わせる)、測った一つだけの知らない旗は断る @test(flags_follow_the_measured_table)
#[must_use]
pub const fn flags(flags: u32) -> Flagged {
    let converting = match (flags & AUTO_CONVERT != 0, flags & SOURCE_QUALITY != 0) {
        (false, _) => None,
        (true, false) => Some(Quality::Fast),
        (true, true) => Some(Quality::Default),
    };
    if flags & !(PLAIN | SOURCE_QUALITY) == 0 && (converting.is_some() || flags & SOURCE_QUALITY == 0) {
        return Flagged::Accepted { evented: flags & EVENT_CALLBACK != 0, converting };
    }
    match flags {
        0x1 | 0x2 | 0x0040_0000 | 0x0080_0000 => Flagged::Refused(INVALID_STREAM_FLAG),
        0x10 | 0x100 | 0x8000 | 0x0001_0000 | SOURCE_QUALITY => Flagged::Refused(INVALID_ARGUMENT),
        _ => Flagged::Unmeasured,
    }
}

/// 周期 `period` (100 ナノ秒の数) を共有モードで受けることを測ったか。区画の大きさは周期に依らない。
///
/// # 契約
/// - 後: 0 から 1 秒までなら真 @test(periods_up_to_a_second_are_measured)
#[must_use]
pub const fn period_measured(period: u64) -> bool {
    period <= LONGEST_PERIOD
}

/// 二つの語を並べた長さ `length` が、負の REFERENCE_TIME か。
///
/// # 契約
/// - 後: 符号付きの 64 ビットで負なら真 @test(negative_lengths_have_the_top_bit)
#[must_use]
pub const fn negative(length: u64) -> bool {
    length.cast_signed() < 0
}

#[cfg(test)]
mod tests;
