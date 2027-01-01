//! IAudioClient::Initialize の共有モードの旗と長さのうち、どれを受けるか。
//!
//! Windows 実機 (guest/wasapiflags.golden) で測った。

use super::audio::Chosen;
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

/// AUDCLNT_E_ENDPOINT_OFFLOAD_NOT_CAPABLE。
const OFFLOAD_NOT_CAPABLE: u32 = 0x8889_0022;
/// AUDCLNT_E_RAW_MODE_UNSUPPORTED。
const RAW_UNSUPPORTED: u32 = 0x8889_0027;
/// 受ける AUDIO_STREAM_CATEGORY の最も大きい値。
pub const LAST_CATEGORY: u32 = 14;
/// 用意を受ける AUDIO_STREAM_CATEGORY の最も大きい値 (より大きい値は E_INVALIDARG)。
const LAST_PLAYED: u32 = 11;
/// AUDCLNT_STREAMOPTIONS_RAW。
const RAW: u32 = 1;
/// AUDCLNT_STREAMOPTIONS_POST_VOLUME_LOOPBACK。
const POST_VOLUME_LOOPBACK: u32 = 8;
/// 定義のある AUDCLNT_STREAMOPTIONS。
const OPTIONS: u32 = 0xF;
/// AudioClientProperties の長さ (Options の無い形と有る形)。
pub const PROPERTY_SIZES: [u32; 2] = [12, 16];
/// InitializeSharedAudioStream の受ける旗: EVENTCALLBACK とセッションの旗。
const SHARED_FLAGS: u32 = EVENT_CALLBACK | 0x7000_0000;
/// 装置の周期のフレームの数。
pub const PERIOD_FRAMES: u32 = 480;

/// SetClientProperties に渡した性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Properties {
    /// cbSize。
    pub size: u32,
    /// bIsOffload。
    pub offload: u32,
    /// eCategory。
    pub category: u32,
    /// Options (12 バイトの形では 0)。
    pub options: u32,
}

/// 用意の前の SetClientProperties の答え (guest/wasapiclient3.golden)。
///
/// # 契約
/// - 後: 大きさが 12 と 16 の他・14 を超える種類・定義の無い旗は E_INVALIDARG、次に RAW は RAW_MODE_UNSUPPORTED、次にオフロードは ENDPOINT_OFFLOAD_NOT_CAPABLE、他は S_OK @test(properties_follow_the_measured_table)
#[must_use]
pub const fn properties(asked: Properties) -> u32 {
    let Properties { size, offload, category, options } = asked;
    if !matches!(size, 12 | 16) || category > LAST_CATEGORY || options & !OPTIONS != 0 {
        return INVALID_ARGUMENT;
    }
    if options & RAW != 0 {
        return RAW_UNSUPPORTED;
    }
    if offload != 0 {
        return OFFLOAD_NOT_CAPABLE;
    }
    0
}

/// 性質 `chosen` を据えたクライアントの用意を断る番号。
///
/// # 契約
/// - 後: POST_VOLUME_LOOPBACK は AUDCLNT_E_INVALID_STREAM_FLAG、次に 11 を超える種類は E_INVALIDARG、他は `None` @test(properties_follow_the_measured_table)
#[must_use]
pub const fn unplayable(chosen: Chosen) -> Option<u32> {
    let Chosen { category, options } = chosen;
    if options & POST_VOLUME_LOOPBACK != 0 {
        Some(INVALID_STREAM_FLAG)
    } else if category > LAST_PLAYED {
        Some(INVALID_ARGUMENT)
    } else {
        None
    }
}

/// InitializeSharedAudioStream の旗を断る番号。
///
/// # 契約
/// - 後: EVENTCALLBACK とセッションの旗の他があれば AUDCLNT_E_INVALID_STREAM_FLAG @test(properties_follow_the_measured_table)
#[must_use]
pub const fn shared_flags(flags: u32) -> Option<u32> {
    if flags & !SHARED_FLAGS != 0 { Some(INVALID_STREAM_FLAG) } else { None }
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
