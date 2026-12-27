//! 二つの形式の間の変換。

use crate::adpcm::{Care, Strides};
use crate::pcm::{self, Converted, Pcm};
use sake_save::Save;
use super::*;

/// 開いた流れの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Conversion {
    /// PCM から PCM。
    #[save(1)]
    Pcm {
        /// 元。
        #[save(1)]
        from: Pcm,
        /// 先。
        #[save(2)]
        to: Pcm,
    },
    /// ADPCM から PCM。
    #[save(2)]
    Decode {
        /// 元。
        #[save(1)]
        from: Adpcm,
        /// 先。
        #[save(2)]
        to: Pcm,
    },
    /// PCM から ADPCM。
    #[save(3)]
    Encode {
        /// 元。
        #[save(1)]
        from: Pcm,
        /// 先。
        #[save(2)]
        to: Adpcm,
    },
}

/// 変換の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manner {
    /// 揃ったブロックだけを使うか (ACM_STREAMCONVERTF_BLOCKALIGN)。
    pub whole: bool,
    /// Microsoft ADPCM のブロックの頭の選び方。
    pub care: Care,
}

impl Conversion {
    /// 流れの開き方 `care` での、`from` から `to`。
    ///
    /// # 契約
    /// - 拒む: ADPCM どうしか、ADPCM と PCM でチャンネルか周波数が違うか、実時間 ([`Care::Quick`]) で間に合わない形式 ([`Codec::prompt`]) なら `None`
    /// - 後: その組の変換 @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmrates::the_default_host_matches_windows)
    #[must_use]
    pub fn new(from: &Format, to: &Format, care: Care) -> Option<Conversion> {
        let late = |format: &Format| matches!(format, Format::Adpcm(Adpcm { codec, channels, rate, .. }) if !codec.prompt(*channels, *rate));
        if care == Care::Quick && (late(from) || late(to)) {
            return None;
        }
        match (*from, *to) {
            (Format::Pcm(from), Format::Pcm(to)) => Some(Conversion::Pcm { from, to }),
            (Format::Adpcm(from), Format::Pcm(to)) => (from.channels == to.channels && from.rate == to.rate).then_some(Conversion::Decode { from, to }),
            (Format::Pcm(from), Format::Adpcm(to)) => (from.channels == to.channels && from.rate == to.rate).then_some(Conversion::Encode { from, to }),
            (Format::Adpcm(_), Format::Adpcm(_)) => None,
        }
    }

    /// 別のファイルの駆動部が変換するか。msacm32.dll の中にある PCM どうしの変換だけが、最後のエラーを変えない。
    ///
    /// # 契約
    /// - 後: PCM どうしなら偽 @test(sake::guests acmadpcm::the_default_host_matches_windows)
    #[must_use]
    pub const fn by_codec(&self) -> bool {
        match self {
            Conversion::Pcm { .. } => false,
            Conversion::Decode { .. } | Conversion::Encode { .. } => true,
        }
    }

    /// 元の `bytes` バイトに要る先のバイト数。
    ///
    /// # 契約
    /// - 拒む: PCM どうしで一フレーム、ADPCM の復号で一ブロックに満たないか、32 ビットを越えれば `None`
    /// - 後: 端数のブロックも一つに数えた大きさ @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmpack::the_default_host_matches_windows)
    #[must_use]
    pub fn forward(&self, bytes: u32) -> Option<u32> {
        match self {
            Conversion::Pcm { from, to } => pcm::size(*from, *to, bytes),
            Conversion::Decode { from, to } => {
                let align = u32::from(from.align);
                if bytes < align {
                    return None;
                }
                bytes.checked_next_multiple_of(align)?.checked_div(align)?.checked_mul(u32::from(from.samples).checked_mul(to.frame())?)
            }
            Conversion::Encode { from, to } => bytes.div_ceil(to.source_block(*from)?.get()).checked_mul(u32::from(to.align)),
        }
    }

    /// 先の `bytes` バイトを満たす元のバイト数。
    ///
    /// # 契約
    /// - 拒む: 先の一つのまとまり (PCM は一フレーム、ADPCM の復号は一ブロックの標本、圧縮は一ブロック) に満たないか、32 ビットを越えれば `None`
    /// - 後: PCM は切り上げたフレーム、ADPCM は収まる全てのブロックの大きさ @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmpack::the_default_host_matches_windows)
    #[must_use]
    pub fn backward(&self, bytes: u32) -> Option<u32> {
        match self {
            Conversion::Pcm { from, to } => pcm::size(*to, *from, bytes),
            Conversion::Decode { from, to } => match bytes.checked_div(u32::from(from.samples).checked_mul(to.frame())?)? {
                0 => None,
                blocks => blocks.checked_mul(u32::from(from.align)),
            },
            Conversion::Encode { from, to } => match bytes.checked_div(u32::from(to.align))? {
                0 => None,
                blocks => blocks.checked_mul(to.source_block(*from)?.get()),
            },
        }
    }

    /// `source` を変換する。出力は `room` バイトまで。`whole` なら元の全てのブロックだけを使う (ACM_STREAMCONVERTF_BLOCKALIGN)。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットを越えれば `None`
    /// - 後: PCM は [`pcm::convert`]。ADPCM の復号は頭から順のブロックの標本で、頭の壊れたブロックがあれば、その前までを書いて 0 バイトと答える。ADPCM への圧縮は [`Adpcm::encode`] @test(sake::guests acmadpcm::the_default_host_matches_windows) @test(sake::guests acmpack::the_default_host_matches_windows)
    /// - 失敗: 変えうる strides — 圧縮した後で大きさを表せないことがある
    #[flux_rs::spec(fn(&Self, &[u8], u32, Manner, &mut Strides) -> Option<Converted>)]
    pub fn convert(&self, source: &[u8], room: u32, manner: Manner, strides: &mut Strides) -> Option<Converted> {
        match self {
            Conversion::Pcm { from, to } => pcm::convert(*from, *to, source, room),
            Conversion::Decode { from, to } => from.decode(*to, source, room, manner.whole),
            Conversion::Encode { from, to } => to.encode(*from, source, room, manner, strides),
        }
    }
}
