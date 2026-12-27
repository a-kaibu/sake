//! ADPCM の形式と、ブロック単位の復号と符号化。

use crate::adpcm::{self, Strides};
use crate::pcm::{self, Bits, Channels, Converted, Pcm};
use sake_num::{Absent, OrAbsent as _, host_len};
use sake_save::Save;
use std::num::NonZeroU32;
use super::*;

/// ADPCM の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Adpcm {
    /// 種類。
    #[save(1)]
    pub(super) codec: Codec,
    /// チャンネル。
    #[save(2)]
    pub(super) channels: Channels,
    /// 標本化周波数。
    #[save(3)]
    pub(super) rate: NonZeroU32,
    /// ブロックのバイト数。
    #[save(4)]
    pub(super) align: u16,
    /// ブロックのフレームの数。
    #[save(5)]
    pub(super) samples: u16,
    /// 平均のバイト数 (nAvgBytesPerSec)。
    #[save(6)]
    pub(super) average: u32,
}

impl Adpcm {
    /// ブロックが `align` バイトの標準の形式。
    ///
    /// # 契約
    /// - 拒む: ブロックの大きさが形式に合わないか、平均のバイト数が 32 ビットを越えれば `None`
    /// - 後: フレームの数を [`Codec::samples`]、平均のバイト数を周波数とブロックのバイト数の積をフレームの数で割った切り捨ての値にした形式 @test(sake::guests acmadpcm::the_default_host_matches_windows)
    pub(super) fn new(codec: Codec, channels: Channels, rate: NonZeroU32, align: u16) -> Option<Adpcm> {
        let samples = u16::try_from(codec.samples(channels, align)?).ok()?;
        let bytes = u64::from(rate.get()).checked_mul(u64::from(align))?.checked_div(u64::from(samples))?;
        Some(Adpcm { codec, channels, rate, align, samples, average: u32::try_from(bytes).ok()? })
    }

    /// WAVEFORMATEX の欄。
    ///
    /// # 契約
    /// - 後: 標本は 4 ビットで、他は形式の値 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub const fn fields(&self) -> Fields {
        Fields { tag: self.codec.tag(), channels: self.channels.number(), rate: self.rate.get(), average: self.average, align: self.align, bits: 4 }
    }

    /// 勧める標準の形式。
    ///
    /// # 契約
    /// - 拒む: 平均のバイト数が 32 ビットを越えれば `None`
    /// - 後: ブロックが [`Adpcm::suggested`] の標準の形式 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub fn standard(codec: Codec, channels: Channels, rate: NonZeroU32) -> Option<Adpcm> {
        Adpcm::new(codec, channels, rate, Adpcm::suggested(channels, rate))
    }

    /// チャンネル。
    ///
    /// # 契約
    /// - 後: 形式の値 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub const fn channels(&self) -> Channels {
        self.channels
    }

    /// 形式のバイト。cbSize と後ろの欄まで。
    ///
    /// # 契約
    /// - 後: 標準の形式のバイト @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = self.fields().bytes();
        bytes.extend(self.codec.extra(self.samples));
        bytes
    }

    /// 勧めるブロックのバイト数。
    ///
    /// # 契約
    /// - 後: チャンネル一つにつき、11025 Hz まで 256、22050 Hz まで 512、その上は 1024 @kani(acm_adpcm_blocks) @test(sake::guests acmstream::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Channels, NonZeroU32) -> u16{v: 256 <= v && v <= 2048})]
    pub(super) const fn suggested(channels: Channels, rate: NonZeroU32) -> u16 {
        let (one, two) = match rate.get() {
            ..=11025 => (256, 512),
            11026..=22050 => (512, 1024),
            _ => (1024, 2048),
        };
        match channels {
            Channels::Mono => one,
            Channels::Stereo => two,
        }
    }
}

impl Adpcm {
    /// `source` のブロックを復号する。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: IMA は足りない最後のブロックを使ったことにして捨て、Microsoft は頭があれば復号する (一つのチャンネルを 8 ビットへ復号するときは、頭の二つの標本を書かない)。収まらない標本は捨て、16 ビットの IMA は一フレームの単位、他は一つの標本の単位で切る @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmpack::the_default_host_matches_windows)
    pub(super) fn decode(&self, to: Pcm, source: &[u8], room: u32, whole: bool) -> Option<Converted> {
        let align = usize::from(self.align).max(1);
        let blocks = source.chunks_exact(align);
        let source = if whole { source.strip_suffix(blocks.remainder()).absent(Absent::NotFound, source) } else { source };
        let used = u32::try_from(source.len()).ok()?;
        let unit = match (self.codec, to.bits) {
            (Codec::Ima, Bits::Sixteen) => to.frame(),
            (Codec::Ms, Bits::Sixteen) => 2,
            (Codec::Ima | Codec::Ms, Bits::Eight) => 1,
        };
        let limit = host_len(room.checked_rem(unit).map(|over| room.saturating_sub(over)).absent(Absent::DividedByZero, 0));
        let head = host_len(self.channels.count().saturating_mul(7));
        let mut bytes = Vec::new();
        for block in source.chunks(align) {
            let samples = match self.codec {
                Codec::Ima if block.len() < align => break,
                Codec::Ms if block.len() < head => break,
                Codec::Ima => adpcm::ima(self.channels, block),
                Codec::Ms => adpcm::ms(self.channels, block),
            };
            let Some(samples) = samples else {
                bytes.truncate(limit);
                return Some(Converted { used, bytes, wrote: 0 });
            };
            // msadp32.acm は、一つのチャンネルを 8 ビットへ復号するときだけ、頭の二つの標本を書かない。
            let skipped = if (self.codec, self.channels, to.bits) == (Codec::Ms, Channels::Mono, Bits::Eight) { 2 } else { 0 };
            for level in samples.into_iter().skip(skipped) {
                pcm::push(&mut bytes, to.bits, level);
            }
        }
        bytes.truncate(limit);
        let wrote = u32::try_from(bytes.len()).ok()?;
        Some(Converted { used, bytes, wrote })
    }
    /// 一ブロックに圧縮する、`from` の元のバイト数。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: ブロックのフレームの数と一フレームのバイト数の積 @test(sake::guests acmpack::the_default_host_matches_windows)
    pub(super) fn source_block(&self, from: Pcm) -> Option<NonZeroU32> {
        NonZeroU32::new(u32::from(self.samples).checked_mul(from.frame())?)
    }

    /// `source` の標本をブロックに圧縮する。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: IMA は足りない最後のブロックを使ったことにして捨てる。Microsoft は偶数のフレームだけを使い、足りない最後のブロックも、頭の足りないフレームを 0 にして圧縮する (元が一フレームだけなら、使ったことにして捨てる)。収まらないバイトは捨て、二つのチャンネルの IMA は 4 バイトの単位で切る @test(sake::guests acmpack::the_default_host_matches_windows)
    /// - 失敗: 変えうる strides — 圧縮した後で大きさを表せないことがある
    #[flux_rs::spec(fn(&Self, Pcm, &[u8], u32, Manner, &mut Strides) -> Option<Converted>)]
    pub(super) fn encode(&self, from: Pcm, source: &[u8], room: u32, manner: Manner, strides: &mut Strides) -> Option<Converted> {
        let block = host_len(self.source_block(from)?.get());
        let pair = host_len(from.frame()).saturating_mul(2);
        let unit = match self.codec {
            Codec::Ima => block,
            Codec::Ms => pair,
        };
        let blocks = if manner.whole { source.strip_suffix(source.chunks_exact(block.max(1)).remainder()).absent(Absent::NotFound, source) } else { source };
        let ready = blocks.strip_suffix(blocks.chunks_exact(unit.max(1)).remainder()).absent(Absent::NotFound, blocks);
        let used = if !manner.whole && (ready.is_empty() || self.codec == Codec::Ima) { source.len() } else { ready.len() };
        let mut bytes = Vec::new();
        for frames in ready.chunks(block.max(1)) {
            let mut samples = pcm::heights(from.bits, frames);
            // msadp32.acm は、ブロックの残りが一フレームだけなら、二つ目を 0 として頭を書く。
            samples.resize(samples.len().max(host_len(self.channels.count()).saturating_mul(2)), 0);
            let packed = match self.codec {
                Codec::Ima => adpcm::pack_ima(self.channels, &samples, strides),
                Codec::Ms => adpcm::pack_ms(self.channels, &samples, manner.care),
            };
            bytes.extend(packed?);
        }
        let grain = match (self.codec, self.channels) {
            (Codec::Ima, Channels::Stereo) => 4,
            (Codec::Ima, Channels::Mono) | (Codec::Ms, Channels::Mono | Channels::Stereo) => 1,
        };
        bytes.truncate(host_len(room.checked_rem(grain).map(|over| room.saturating_sub(over)).absent(Absent::DividedByZero, 0)));
        let wrote = u32::try_from(bytes.len()).ok()?;
        Some(Converted { used: u32::try_from(used).ok()?, bytes, wrote })
    }
}
