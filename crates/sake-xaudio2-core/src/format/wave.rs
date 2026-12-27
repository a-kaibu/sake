//! WAVEFORMATEX の欄と、その形式を受けるかの判定。

use sake_num::{Absent, OrAbsent as _};
use crate::adpcm::Adpcm;
use crate::units::{Channels, Rate};
use super::*;

/// WAVEFORMATEX の 18 バイトと、WAVE_FORMAT_EXTENSIBLE ならその後ろの 22 バイトの欄。
#[derive(Clone, Copy, Debug)]
pub struct Wave {
    /// wFormatTag。
    pub tag: u16,
    /// nChannels。
    pub channels: u16,
    /// nSamplesPerSec。
    pub rate: u32,
    /// nAvgBytesPerSec。
    pub average: u32,
    /// nBlockAlign。
    pub align: u16,
    /// wBitsPerSample。
    pub bits: u16,
    /// cbSize。
    pub extra: u16,
    /// 後ろの欄。
    pub wide: Option<Wide>,
    /// wFormatTag が 2 で cbSize が 32 の時の、後ろの欄。
    pub adpcm: Option<Adpcm>,
}

/// WAVEFORMATEXTENSIBLE の後ろの欄。
#[derive(Clone, Copy, Debug)]
pub struct Wide {
    /// wValidBitsPerSample。
    pub valid: u16,
    /// dwChannelMask。
    pub mask: u32,
    /// SubFormat の形式の番号。形式の番号の GUID (KSDATAFORMAT_SUBTYPE) でなければ `None`。
    pub kind: Option<u16>,
}

/// 形式の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 受ける。
    Accepted(Format),
    /// XAUDIO2_E_INVALID_CALL で断る。
    Refused,
    /// 圧縮した形式。
    Compressed(Compression),
}

/// 圧縮の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    /// Windows Media Audio (WMA 2・WMA 3・xWMA)。
    Wma,
}

impl Wave {
    /// 形式を受けるか。
    ///
    /// # 契約
    /// - 後: 1 から 64 チャンネル、1000 から 200000 Hz の、8・16・24・32 ビットの整数か 32 ビットの単精度で、標本のバイト数と一秒のバイト数の合うものを受ける。拡張の形式は後ろの長さが 22 以上、使うビットの数が 0 か決まった数で一つの値に収まり、話者の配置が 0 かチャンネルの数と同じ数の話者のもの @kani(xaudio2_accepted_formats_agree)
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        let tag = match self.wide {
            None => Some(self.tag),
            Some(wide) => wide.kind,
        };
        let (Some(rate), Some(channels)) = (Rate::new(self.rate), Channels::new(u32::from(self.channels))) else { return Verdict::Refused };
        if self.wide.is_some_and(|wide| self.extra < EXTRA || !(wide.mask == 0 || wide.mask.count_ones() == u32::from(self.channels))) {
            return Verdict::Refused;
        }
        let Some(tag) = tag else { return Verdict::Refused };
        let sample = match (tag, self.bits) {
            (1, 8) => Sample::Unsigned8,
            (1, 16) => Sample::Signed16,
            (1, 24) => Sample::Signed24,
            (1, 32) => Sample::Signed32,
            (3, 32) => Sample::Float32,
            (2, 4) => return self.adpcm(rate, channels),
            (0x161 | 0x162 | 0x166, 16) => return Verdict::Compressed(Compression::Wma),
            _ => return Verdict::Refused,
        };
        let valid = self.wide.is_none_or(|wide| match sample {
            Sample::Float32 => matches!(wide.valid, 0 | 32),
            Sample::Unsigned8 | Sample::Signed16 | Sample::Signed24 | Sample::Signed32 => matches!(wide.valid, 0 | 8 | 16 | 20 | 24 | 32) && wide.valid <= self.bits,
        });
        let speakers = if self.wide.is_none_or(|wide| wide.mask == 0 || mask_of(channels) == Some(wide.mask)) { Speakers::Usual } else { Speakers::Chosen };
        let format = Format { rate, channels, sample, speakers, block: None };
        let average = u64::from(self.rate).saturating_mul(u64::from(format.align()));
        if valid && u32::from(self.align) == format.align() && u64::from(self.average) == average { Verdict::Accepted(format) } else { Verdict::Refused }
    }

    /// Microsoft ADPCM の形式を受けるか。nAvgBytesPerSec は見ない。
    pub(super) fn adpcm(&self, rate: Rate, channels: Channels) -> Verdict {
        let block = self.adpcm.filter(|_| self.extra == 32 && self.wide.is_none()).and_then(|adpcm| adpcm.block(channels, self.align));
        block.map(|block| Verdict::Accepted(Format { rate, channels, sample: Sample::Signed16, speakers: Speakers::Usual, block: Some(block) })).absent(Absent::Declined, Verdict::Refused)
    }
}
