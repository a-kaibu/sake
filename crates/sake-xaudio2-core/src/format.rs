//! ソース声の形式 (WAVEFORMATEX・WAVEFORMATEXTENSIBLE)。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::single::nearest_f32;
use sake_save::Save;

use crate::adpcm::{Adpcm, Block, Unmeasured};
use crate::pace::Walk;
use crate::queue::{Asked, Region};
use crate::units::{Channels, Frames, Rate};

/// WAVE_FORMAT_EXTENSIBLE。
pub const EXTENSIBLE: u16 = 0xFFFE;
/// WAVEFORMATEXTENSIBLE の、WAVEFORMATEX の後ろのバイト数。
const EXTRA: u16 = 22;
/// 話者の配置の無い形式の、チャンネルの数 (1 から 8) ごとの配置。GetChannelMask の答えも同じ表。
const MASKS: [u32; 8] = [0x4, 0x3, 0xB, 0x33, 0x3B, 0x60F, 0x70F, 0x63F];

/// 一つの標本の一つのチャンネルの表し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Sample {
    /// 0x80 を無音とする 8 ビット。
    #[save(1)]
    Unsigned8,
    /// 16 ビット。
    #[save(2)]
    Signed16,
    /// 24 ビット。
    #[save(3)]
    Signed24,
    /// 32 ビット。
    #[save(4)]
    Signed32,
    /// 単精度。
    #[save(5)]
    Float32,
}

impl Sample {
    /// 一つの値のバイト数。
    ///
    /// # 契約
    /// - 後: 表し方ごとの 1 から 4
    #[flux_rs::spec(fn(Self) -> u16{v: 1 <= v && v <= 4})]
    const fn bytes(self) -> u16 {
        match self {
            Sample::Unsigned8 => 1,
            Sample::Signed16 => 2,
            Sample::Signed24 => 3,
            Sample::Signed32 | Sample::Float32 => 4,
        }
    }

    /// 無音の標本だけか。
    #[must_use]
    pub fn silent(self, bytes: &[u8]) -> bool {
        let quiet = match self {
            Sample::Unsigned8 => 0x80,
            Sample::Signed16 | Sample::Signed24 | Sample::Signed32 | Sample::Float32 => 0,
        };
        bytes.iter().all(|byte| *byte == quiet)
    }

    /// 並んだ標本 `bytes` の値。
    #[must_use]
    pub fn values(self, bytes: &[u8]) -> Vec<f32> {
        bytes.chunks_exact(usize::from(self.bytes())).map(|value| self.value(value)).collect()
    }

    /// 小さい端から並ぶ一つの値。
    ///
    /// # 契約
    /// - 後: 整数は最大の振幅で割った数 (8 ビットは 0x80 を引いてから)、単精度はそのまま @kani(xaudio2_samples_stay_in_range)
    pub(crate) fn value(self, bytes: &[u8]) -> f32 {
        let word = |shift: usize| {
            let mut word = [0u8; 4];
            for (to, from) in word.iter_mut().skip(shift).zip(bytes) {
                *to = *from;
            }
            word
        };
        // 整数はどれも 32 ビットの上へ寄せるので、割る数は 2^31 で共通。
        let scaled = |value: i32| nearest_f32(i64::from(value)) / 2_147_483_648.0;
        match self {
            Sample::Unsigned8 => scaled(i32::from_le_bytes(word(3)) ^ i32::MIN),
            Sample::Signed16 => scaled(i32::from_le_bytes(word(2))),
            Sample::Signed24 => scaled(i32::from_le_bytes(word(1))),
            Sample::Signed32 => scaled(i32::from_le_bytes(word(0))),
            Sample::Float32 => f32::from_le_bytes(word(0)),
        }
    }
}

/// 話者の配置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Speakers {
    /// チャンネルの数の既定の配置。
    #[save(1)]
    Usual,
    /// 他の配置 (既定の行列が、チャンネルの数だけでは決まらない)。
    #[save(2)]
    Chosen,
}

/// 確かめたソース声の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(valid = |format: &Format| format.block.is_none() || format.sample == Sample::Signed16)]
pub struct Format {
    /// 周波数。
    #[save(1)]
    rate: Rate,
    /// チャンネルの数。
    #[save(2)]
    channels: Channels,
    /// 表し方。
    #[save(3)]
    sample: Sample,
    /// 話者の配置。
    #[save(4)]
    speakers: Speakers,
    /// Microsoft ADPCM のブロック。読む時に `sample` (16 ビット) の標本に復号する。
    #[save(5, absent = None)]
    block: Option<Block>,
}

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
    fn adpcm(&self, rate: Rate, channels: Channels) -> Verdict {
        let block = self.adpcm.filter(|_| self.extra == 32 && self.wide.is_none()).and_then(|adpcm| adpcm.block(channels, self.align));
        block.map(|block| Verdict::Accepted(Format { rate, channels, sample: Sample::Signed16, speakers: Speakers::Usual, block: Some(block) })).absent(Absent::Declined, Verdict::Refused)
    }
}

impl Format {
    /// 周波数。
    #[must_use]
    pub const fn rate(self) -> Rate {
        self.rate
    }

    /// 周波数だけを `rate` に替えた形式 (SetSourceSampleRate)。
    #[must_use]
    pub const fn at_rate(self, rate: Rate) -> Format {
        Format { rate, ..self }
    }

    /// チャンネルの数。
    #[must_use]
    pub const fn channels(self) -> Channels {
        self.channels
    }

    /// 一つの値の表し方。
    #[must_use]
    pub const fn sample(self) -> Sample {
        self.sample
    }

    /// 話者の配置。
    #[must_use]
    pub const fn speakers(self) -> Speakers {
        self.speakers
    }

    /// 読む単位 (nBlockAlign) のバイト数。
    #[must_use]
    pub fn align(self) -> u32 {
        let plain = u32::from(self.channels.count()).saturating_mul(u32::from(self.sample.bytes()));
        self.block.map(|block| block.bytes(self.channels)).absent(Absent::Unset, plain)
    }

    /// 読む単位一つの標本の数 (ADPCM のブロックの標本の数、他は 1)。
    #[must_use]
    pub fn grain(self) -> u32 {
        self.block.map(Block::frames).absent(Absent::Unset, 1)
    }

    /// 単位の区切りの上の `frames` 標本の、バイト数。
    #[must_use]
    pub fn bytes(self, Frames(frames): Frames) -> u32 {
        frames.checked_div(self.grain()).map(|blocks| blocks.saturating_mul(self.align())).absent(Absent::DividedByZero, 0)
    }

    /// `bytes` バイトのバッファの、頼まれた範囲 (SubmitSourceBuffer)。
    ///
    /// # 契約
    /// - 拒む: バイト数か範囲の欄が単位の区切りに無い、または [`Region::new`] の拒む範囲なら `None`
    #[must_use]
    pub fn region(self, bytes: u32, asked: Asked) -> Option<Region> {
        if bytes.checked_rem(self.align()) != Some(0) || !asked.on(self.grain()) {
            return None;
        }
        let frames = bytes.checked_div(self.align())?.checked_mul(self.grain())?;
        Region::new(Frames(frames), asked)
    }

    /// ADPCM なら、読んだバイトを復号した [`Format::sample`] の表し方の標本。他は読んだまま使うので `None`。
    ///
    /// # Errors
    /// ADPCM のブロックの係数の番号が分からなければ [`Unmeasured`]。
    pub fn decoded(self, bytes: &[u8]) -> Result<Option<Vec<u8>>, Unmeasured> {
        match self.block {
            None => Ok(None),
            Some(block) => match block.decode(self.channels, bytes) {
                Ok(samples) => Ok(Some(samples)),
                Err(unmeasured) => Err(unmeasured),
            },
        }
    }

    /// 位置の進め方。
    ///
    /// # 契約
    /// - 後: 16 ビットの 1・2 チャンネルは塊の進め方、他は一標本ずつ
    #[must_use]
    pub const fn walk(self) -> Walk {
        match (self.sample, self.channels.count()) {
            (Sample::Signed16, 1) => Walk::Mono16,
            (Sample::Signed16, 2) => Walk::Stereo16,
            (Sample::Unsigned8 | Sample::Signed16 | Sample::Signed24 | Sample::Signed32 | Sample::Float32, _) => Walk::Single,
        }
    }
}

/// チャンネルの数の既定の話者の配置。
///
/// # 契約
/// - 拒む: 8 を越えれば `None`
/// - 後: GetChannelMask の答え
#[must_use]
pub fn mask_of(channels: Channels) -> Option<u32> {
    MASKS.get(usize::from(channels.count()).checked_sub(1)?).copied()
}

#[cfg(test)]
mod tests;
