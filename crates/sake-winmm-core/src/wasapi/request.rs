//! IAudioClient::Initialize の共有モードの旗と長さのうち、どれを受けるか。
//!
//! Windows 実機 (guest/wasapiflags.golden) で測った。

use super::convert::Quality;

/// AUDCLNT_STREAMFLAGS_EVENTCALLBACK。
const EVENT_CALLBACK: u32 = 0x0004_0000;
/// AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM。
const AUTO_CONVERT: u32 = 0x8000_0000;
/// AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY (AUTOCONVERTPCM と合わせてだけ受ける)。
const SOURCE_QUALITY: u32 = 0x0800_0000;
/// ほかの何より先に E_INVALIDARG にする旗 (AUDCLNT_STREAMFLAGS_CROSSPROCESS)。
const CROSS_PROCESS: u32 = 0x0001_0000;
/// AUDCLNT_E_INVALID_STREAM_FLAG にする旗。
const STREAM_FLAGS: u32 = 0x00C0_0003;
/// E_INVALIDARG にする旗 (0x8 から 0x8000)。
const ARGUMENT_FLAGS: u32 = 0x0000_FFF8;
/// AUDCLNT_STREAMFLAGS_LOOPBACK (取り込みの流れになる)。
const LOOPBACK: u32 = 0x0002_0000;
/// AUDCLNT_STREAMFLAGS_RATEADJUST (区画の大きさが変わる)。
const RATE_ADJUST: u32 = 0x0010_0000;
/// AUDCLNT_SESSIONFLAGS_EXPIREWHENUNOWNED の下の旗で、LOOPBACK と一緒だと E_INVALIDARG。
const NOT_WITH_LOOPBACK: u32 = 0x0100_0000;
/// AUDCLNT_E_INVALID_STREAM_FLAG。
const INVALID_STREAM_FLAG: u32 = 0x8889_0021;
/// E_INVALIDARG。
const INVALID_ARGUMENT: u32 = 0x8007_0057;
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

/// 共有モードの旗 `flags` の受け方 (guest/wasapiflags.golden)。共有モードの周期は、どの値でも受けて区画の大きさを変えない。
///
/// # 契約
/// - 後: 上から順に、CROSSPROCESS は E_INVALIDARG、AUDCLNT_E_INVALID_STREAM_FLAG の旗はその番号、0x8 から 0x8000 と単独の SRC_DEFAULT_QUALITY と LOOPBACK の組は E_INVALIDARG、LOOPBACK と RATEADJUST は測っていない流れ、他は受ける @test(flags_follow_the_measured_table)
#[must_use]
pub const fn flags(flags: u32) -> Flagged {
    if flags & CROSS_PROCESS != 0 {
        return Flagged::Refused(INVALID_ARGUMENT);
    }
    if flags & STREAM_FLAGS != 0 {
        return Flagged::Refused(INVALID_STREAM_FLAG);
    }
    let quality_alone = flags & SOURCE_QUALITY != 0 && flags & AUTO_CONVERT == 0;
    let loopback_clash = flags & LOOPBACK != 0 && flags & NOT_WITH_LOOPBACK != 0;
    if flags & ARGUMENT_FLAGS != 0 || quality_alone || loopback_clash {
        return Flagged::Refused(INVALID_ARGUMENT);
    }
    if flags & (LOOPBACK | RATE_ADJUST) != 0 {
        return Flagged::Unmeasured;
    }
    let converting = match (flags & AUTO_CONVERT != 0, flags & SOURCE_QUALITY != 0) {
        (false, _) => None,
        (true, false) => Some(Quality::Fast),
        (true, true) => Some(Quality::Default),
    };
    Flagged::Accepted { evented: flags & EVENT_CALLBACK != 0, converting }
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
