//! WAVEFORMATEX の欄の読み書き。

use crate::pcm::{Bits, Channels, Pcm};
use sake_num::{Absent, OrAbsent as _};
use std::num::NonZeroU32;
use super::*;

/// WAVEFORMATEX の頭の 16 バイトから分かること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head {
    /// これだけで決まる。標準の PCM なら形式、そうでない PCM なら `None`。
    Pcm(Option<Format>),
    /// ADPCM で、後ろの欄を読めば決まる。
    Adpcm(Extended),
    /// ADPCM で、欄が標準の形にならない。
    Unfit,
    /// PCM と二つの ADPCM の他の番号。
    Other(u16),
}

/// 後ろの欄を読んで確かめる ADPCM の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extended {
    /// 頭の欄に合う標準の形式。
    pub(super) adpcm: Adpcm,
    /// 読んだ頭の欄。
    pub(super) fields: Fields,
}

impl Head {
    /// 欄 `fields` から。
    ///
    /// # 契約
    /// - 後: 番号の種類。ADPCM はチャンネル・周波数・ブロックから標準の形式を作れなければ [`Head::Unfit`] @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub fn new(fields: Fields) -> Head {
        let codec = match fields.tag {
            TAG_PCM => return Head::Pcm(Format::pcm(&fields)),
            TAG_IMA => Codec::Ima,
            TAG_MS => Codec::Ms,
            tag => return Head::Other(tag),
        };
        let standard = channels(fields.channels).zip(NonZeroU32::new(fields.rate)).and_then(|(channels, rate)| Adpcm::new(codec, channels, rate, fields.align));
        standard.map(|adpcm| Head::Adpcm(Extended { adpcm, fields })).absent(Absent::Declined, Head::Unfit)
    }
}

impl Extended {
    /// 標準の後ろの欄 (cbSize から) のバイト数。
    ///
    /// # 契約
    /// - 後: 種類の後ろの欄の長さ @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub fn extra_len(&self) -> usize {
        self.adpcm.codec.extra(self.adpcm.samples).len()
    }

    /// 後ろの欄 `extra` を読んだ後の形式。
    ///
    /// # 契約
    /// - 拒む: 後ろの欄か、平均のバイト数の他の欄が標準と違えば `None`
    /// - 後: 標準の形式 (平均のバイト数はどの値でもよい) @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub fn check(&self, extra: &[u8]) -> Option<Format> {
        let own = self.adpcm.fields();
        let standard = extra == self.adpcm.codec.extra(self.adpcm.samples) && (Fields { average: own.average, ..self.fields }) == own;
        standard.then_some(Format::Adpcm(self.adpcm))
    }
}

/// WAVEFORMATEX の頭の 16 バイトの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields {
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
}

impl Fields {
    /// 小さい端の四語から。
    ///
    /// # 契約
    /// - 後: 並びの順の欄 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(words: [u32; 4]) -> Fields {
        let [kind, rate, average, block] = words;
        let [tag_low, tag_high, channels_low, channels_high] = kind.to_le_bytes();
        let [align_low, align_high, bits_low, bits_high] = block.to_le_bytes();
        Fields {
            tag: u16::from_le_bytes([tag_low, tag_high]),
            channels: u16::from_le_bytes([channels_low, channels_high]),
            rate,
            average,
            align: u16::from_le_bytes([align_low, align_high]),
            bits: u16::from_le_bytes([bits_low, bits_high]),
        }
    }

    /// 標準の PCM の欄。
    ///
    /// # 契約
    /// - 後: ブロックは一フレームのバイト数、平均はそれと周波数の (32 ビットで回る) 積 @kani(acm_pcm_shapes) @test(sake::guests acmpcm::the_default_host_matches_windows)
    #[must_use]
    pub const fn pcm(channels: Channels, rate: u32, bits: Bits) -> Fields {
        let (align, frame, bits) = match (channels, bits) {
            (Channels::Mono, Bits::Eight) => (1, 1, 8),
            (Channels::Mono, Bits::Sixteen) => (2, 2, 16),
            (Channels::Stereo, Bits::Eight) => (2, 2, 8),
            (Channels::Stereo, Bits::Sixteen) => (4, 4, 16),
        };
        Fields { tag: TAG_PCM, channels: channels.number(), rate, average: rate.wrapping_mul(frame), align, bits }
    }

    /// 小さい端のバイト。
    ///
    /// # 契約
    /// - 後: [`Fields::new`] が同じ欄に戻すバイト @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(16);
        bytes.extend(self.tag.to_le_bytes());
        bytes.extend(self.channels.to_le_bytes());
        bytes.extend(self.rate.to_le_bytes());
        bytes.extend(self.average.to_le_bytes());
        bytes.extend(self.align.to_le_bytes());
        bytes.extend(self.bits.to_le_bytes());
        bytes
    }
}

/// チャンネルの数から。
///
/// # 契約
/// - 拒む: 1 と 2 の他なら `None`
/// - 後: その数 @kani(acm_pcm_shapes)
#[must_use]
pub const fn channels(count: u16) -> Option<Channels> {
    match count {
        1 => Some(Channels::Mono),
        2 => Some(Channels::Stereo),
        _ => None,
    }
}

/// ビット数から。
///
/// # 契約
/// - 拒む: 8 と 16 の他なら `None`
/// - 後: その数 @kani(acm_pcm_shapes)
#[must_use]
pub const fn bits(count: u16) -> Option<Bits> {
    match count {
        8 => Some(Bits::Eight),
        16 => Some(Bits::Sixteen),
        _ => None,
    }
}

/// PCM の標準の WAVEFORMATEX の欄。
///
/// # 契約
/// - 後: [`Fields::pcm`] の欄 @test(sake::guests acmpcm::the_default_host_matches_windows)
pub(super) const fn pcm_fields(pcm: Pcm) -> Fields {
    Fields::pcm(pcm.channels, pcm.rate.get(), pcm.bits)
}

/// sake が変換をする種類か。
///
/// # 契約
/// - 後: PCM と二つの ADPCM なら真 @test(sake::guests acmuser::the_default_host_matches_windows)
#[must_use]
pub fn converted(tag: u32) -> bool {
    [TAG_PCM, TAG_IMA, TAG_MS].iter().any(|known| u32::from(*known) == tag)
}
