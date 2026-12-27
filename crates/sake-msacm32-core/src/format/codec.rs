//! 圧縮の形式の番号と、ブロックの形。

use crate::adpcm::PAIRS;
use crate::pcm::Channels;
use sake_save::Save;
use std::num::NonZeroU32;

/// WAVE_FORMAT_PCM。
pub const TAG_PCM: u16 = 1;

/// WAVE_FORMAT_ADPCM。
pub const TAG_MS: u16 = 2;

/// WAVE_FORMAT_DVI_ADPCM。
pub const TAG_IMA: u16 = 0x11;

/// WAVE_FORMAT_ALAW。
pub const TAG_ALAW: u16 = 6;

/// WAVE_FORMAT_MULAW。
pub const TAG_ULAW: u16 = 7;

/// WAVE_FORMAT_GSM610。
pub const TAG_GSM: u16 = 0x31;

/// WAVE_FORMAT_MPEGLAYER3。
pub const TAG_MPEG: u16 = 0x55;

/// IMA ADPCM の駆動部が実時間で間に合うとする、一秒の標本の数の上限 (二つのチャンネルの 44100 Hz)。
pub(super) const IMA_SAMPLES: u32 = 88200;

/// ADPCM の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Codec {
    /// IMA ADPCM (imaadp32.acm)。
    #[save(1)]
    Ima,
    /// Microsoft ADPCM (msadp32.acm)。
    #[save(2)]
    Ms,
}

impl Codec {
    /// 形式の番号。
    ///
    /// # 契約
    /// - 後: IMA は 0x11、Microsoft は 2 @kani(acm_adpcm_blocks)
    #[must_use]
    pub const fn tag(self) -> u16 {
        match self {
            Codec::Ima => TAG_IMA,
            Codec::Ms => TAG_MS,
        }
    }

    /// チャンネル一つの、頭のバイト数と、頭が持つ標本の数。
    ///
    /// # 契約
    /// - 後: IMA は (4, 1)、Microsoft は (7, 2) @kani(acm_adpcm_blocks)
    #[flux_rs::spec(fn(Self) -> (u32{v: v == 4 || v == 7}, u32{v: v == 1 || v == 2}))]
    pub(super) const fn head(self) -> (u32, u32) {
        match self {
            Codec::Ima => (4, 1),
            Codec::Ms => (7, 2),
        }
    }

    /// 実時間の流れで間に合うとする形式か。
    ///
    /// # 契約
    /// - 後: IMA は一秒の標本 (チャンネルの数と周波数の積) が [`IMA_SAMPLES`] まで、Microsoft はいつも真 @kani(acm_adpcm_prompt) @test(sake::guests acmrates::the_default_host_matches_windows)
    pub(super) const fn prompt(self, channels: Channels, rate: NonZeroU32) -> bool {
        match self {
            Codec::Ima => rate.get().saturating_mul(channels.count()) <= IMA_SAMPLES,
            Codec::Ms => true,
        }
    }

    /// `align` バイトのブロックのフレームの数。
    ///
    /// # 契約
    /// - 拒む: 差分が無いか、IMA で二つのチャンネルの 4 バイトの組が割り切れなければ `None`
    /// - 後: 頭の標本と、4 ビットに一つの差分の数の和 @kani(acm_adpcm_blocks) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    #[must_use]
    pub fn samples(self, channels: Channels, align: u16) -> Option<u32> {
        let (head, kept) = self.head();
        let count = channels.count();
        let codes = u32::from(align).checked_sub(head.saturating_mul(count))?;
        let whole = match self {
            Codec::Ima => codes.checked_rem(count.saturating_mul(4))? == 0,
            Codec::Ms => true,
        };
        if codes == 0 || !whole {
            return None;
        }
        codes.saturating_mul(2).checked_div(count)?.checked_add(kept)
    }

    /// WAVEFORMATEX の後ろの欄 (cbSize から) の、`samples` フレームのブロックの標準の値。
    ///
    /// # 契約
    /// - 後: IMA は (2, フレームの数)、Microsoft は (32, フレームの数, 7, 標準の係数) @test(sake::guests acmadpcm::the_default_host_matches_windows)
    pub(super) fn extra(self, samples: u16) -> Vec<u8> {
        let mut words = match self {
            Codec::Ima => vec![2, samples],
            Codec::Ms => vec![32, samples, 7],
        };
        if self == Codec::Ms {
            for (near, far) in PAIRS {
                words.push(u16::from_le_bytes(near.to_le_bytes()));
                words.push(u16::from_le_bytes(far.to_le_bytes()));
            }
        }
        words.into_iter().flat_map(u16::to_le_bytes).collect()
    }
}
