//! acmStream と acmFormat の扱う形式 (WAVEFORMATEX) と、その変換の計算。決まりは全て Windows 実機 (guest/acm*.golden) で測った。

mod conversion;
pub use self::conversion::{Conversion, Manner};
mod fields;
pub use self::fields::{Head, Extended, Fields, channels, bits, converted};
use self::fields::{pcm_fields};
mod blocks;
pub use self::blocks::{Adpcm};
mod codec;
pub use self::codec::{TAG_PCM, TAG_MS, TAG_IMA, TAG_ALAW, TAG_ULAW, TAG_GSM, TAG_MPEG, Codec};
use crate::pcm::Pcm;
use std::num::NonZeroU32;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 変換できる形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// PCM。
    Pcm(Pcm),
    /// ADPCM。
    Adpcm(Adpcm),
}

impl Format {
    /// 欄 `fields` の PCM。
    ///
    /// # 契約
    /// - 拒む: 1・2 チャンネル、0 でない周波数、8・16 ビット、合ったブロックと平均でなければ `None`
    /// - 後: その PCM @test(sake::guests acmstream::the_default_host_matches_windows)
    fn pcm(fields: &Fields) -> Option<Format> {
        let pcm = Pcm { channels: channels(fields.channels)?, rate: NonZeroU32::new(fields.rate)?, bits: bits(fields.bits)? };
        (pcm_fields(pcm) == *fields).then_some(Format::Pcm(pcm))
    }

    /// wFormatTag。
    ///
    /// # 契約
    /// - 後: 種類の番号 @test(sake::guests acmstream::the_default_host_matches_windows)
    #[must_use]
    pub const fn tag(&self) -> u16 {
        match self {
            Format::Pcm(_) => TAG_PCM,
            Format::Adpcm(adpcm) => adpcm.codec.tag(),
        }
    }
}
