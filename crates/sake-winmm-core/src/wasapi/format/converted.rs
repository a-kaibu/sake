//! AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM を付けたときの、形式の受け方。
//!
//! Windows 実機 (guest/wasapiconvert.golden) で測った。

use super::{Layout, Sample, Shape, TAG_FLOAT, TAG_PCM};
use crate::wasapi::convert::{Quality, least};

/// AUDCLNT_E_UNSUPPORTED_FORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8889_0008;
/// E_INVALIDARG。
const INVALID_ARGUMENT: u32 = 0x8007_0057;
/// WAVE_FORMAT_ALAW。
const TAG_ALAW: u16 = 6;
/// WAVE_FORMAT_MULAW。
const TAG_MULAW: u16 = 7;
/// 受ける最も高い周波数。
const HIGHEST_RATE: u32 = 384_000;
/// WAVEFORMATEXTENSIBLE で受けることを測った最も多いチャンネルの数。
const MOST_CHANNELS: u16 = 32;

/// 変換する流れの、形式への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Converted {
    /// 受ける。
    Accepted {
        /// フレームの形。
        layout: Layout,
        /// 周波数。
        rate: u32,
    },
    /// この返り値で断る。
    Refused(u32),
    /// 測っていない形式。
    Unmeasured,
}

impl Shape {
    /// 変換してよいときの答え。
    ///
    /// # 契約
    /// - 後: 欄の食い違いと 2 より多いチャンネルの WAVEFORMATEX は E_INVALIDARG、扱わない表し方と範囲の外の周波数は AUDCLNT_E_UNSUPPORTED_FORMAT、
    ///   測った周波数の整数と浮動小数点は受ける @test(converted_formats_follow_the_measured_table) @test(sake::guests wasapiconvert::the_default_host_matches_windows)
    #[must_use]
    pub fn converted(self) -> Converted {
        let sample = match (self.tag, self.bits) {
            (TAG_PCM, 12) | (TAG_FLOAT, 16) => return Converted::Refused(INVALID_ARGUMENT),
            (TAG_FLOAT, 64) | (TAG_ALAW | TAG_MULAW, 8) => return Converted::Refused(UNSUPPORTED_FORMAT),
            (tag, bits) => match Sample::of(tag, bits) {
                Some(sample) => sample,
                None => return Converted::Unmeasured,
            },
        };
        if self.channels == 0 || self.rate == 0 || (self.extension.is_none() && self.channels > 2) {
            return Converted::Refused(INVALID_ARGUMENT);
        }
        let align = u32::from(self.channels).saturating_mul(u32::from(sample.width()));
        if u32::from(self.align) != align || Some(self.average) != self.rate.checked_mul(align) {
            return Converted::Refused(INVALID_ARGUMENT);
        }
        if let Some((valid, mask)) = self.extension {
            let placed = mask == 0 || mask.count_ones() == u32::from(self.channels);
            if valid != self.bits || !placed || self.channels > MOST_CHANNELS {
                return Converted::Unmeasured;
            }
        }
        match self.rate {
            1 | 2 => Converted::Refused(UNSUPPORTED_FORMAT),
            rate if rate > HIGHEST_RATE => Converted::Refused(UNSUPPORTED_FORMAT),
            rate if least(rate, Quality::Fast).is_some() => Converted::Accepted { layout: Layout { sample, channels: self.channels }, rate },
            _ => Converted::Unmeasured,
        }
    }
}
