//! 音のバッファに据える形式 (WAVEFORMATEX と WAVEFORMATEXTENSIBLE) の検査と、GetFormat が返すバイト。
//!
//! Windows 実機 (guest/dsformat.golden) で測った規則:
//! - PCM・浮動小数・WAVEFORMATEXTENSIBLE の PCM と浮動小数は、フレームの大きさ・平均のバイト数・周波数 (100 から 200000)・ビットの数が
//!   合わなければ、協調レベルを見る前に E_INVALIDARG。WAVEFORMATEXTENSIBLE は続きが 22 バイトより短いか、有効なビットが器より多くても同じ。
//! - 一次バッファは、知らない形式も中身を見ずに覚える。3 チャンネル以上の PCM は WAVEFORMATEXTENSIBLE でなければ DSERR_ALLOCATED。
//!   16 ビットの器の 8 ビットの PCM は、8 ビットの PCM の形式に直して覚える。
//! - 二次バッファは、知らない形式には NULL を書いて E_NOTIMPL、3 チャンネル以上の PCM と 16 ビットの器の 8 ビットには NULL を書いて E_INVALIDARG。
//! - 覚えた形式は、PCM なら cbSize を 0 にし、有効なビットの 0 は器のビットの数にする。他は渡したバイトのまま。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::bytes::{u16_at, u32_at};

/// WAVE_FORMAT_PCM。
const PCM: u16 = 1;
/// WAVE_FORMAT_IEEE_FLOAT。
const FLOAT: u16 = 3;
/// WAVE_FORMAT_EXTENSIBLE。
const EXTENSIBLE: u16 = 0xFFFE;
/// WAVEFORMATEXTENSIBLE の、WAVEFORMATEX に続くバイト数。
const EXTENSION: u16 = 22;
/// KSDATAFORMAT_SUBTYPE の、形式の番号 (先頭の 4 バイト) に続くバイト。
const SUBTYPE_TAIL: [u8; 12] = [0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71];

/// 音の値の意味: 形式の番号と、WAVEFORMATEXTENSIBLE ならその GUID で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Samples {
    /// 整数。
    Integer,
    /// 浮動小数。
    Float,
    /// 他 (圧縮した形式と知らない番号)。
    Other,
}

/// 検査に使う形式の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// 値の意味。
    pub samples: Samples,
    /// WAVEFORMATEXTENSIBLE なら、続きのバイト数と有効なビットの数。
    pub extended: Option<(u16, u16)>,
    /// チャンネル数。
    pub channels: u16,
    /// 周波数。
    pub rate: u32,
    /// 一秒の平均のバイト数。
    pub average: u32,
    /// フレームのバイト数。
    pub align: u16,
    /// 一つの値の器のビットの数。
    pub bits: u16,
}

/// 形式の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// そのまま覚える。
    Direct,
    /// WAVEFORMATEXTENSIBLE でない 3 チャンネル以上。
    Crowded,
    /// 16 ビットの器の 8 ビットの PCM。
    Narrowed,
    /// 知らない形式。
    Foreign,
    /// 値が合わない。
    Invalid,
    /// Windows で測っていない組。
    Unmeasured,
}

/// 値の合った形式か: 器のビットの数・フレーム・平均・周波数。
///
/// # 契約
/// - 後: 1 チャンネル以上で、器が 8 ビットの倍数で、フレームがチャンネルごとの器の和、平均が周波数とフレームの積、周波数が 100 から 200000 なら真 @kani(dsound_wave_verdicts) @test(sake::guests dsformat::the_default_host_matches_windows)
#[must_use]
pub fn consistent(head: Head) -> bool {
    head.channels != 0
        && head.bits.is_multiple_of(8)
        && crate::clock::Shape { channels: head.channels, bits: head.bits, rate: head.rate, align: head.align, average: head.average }.framed()
        && (100..=200_000).contains(&head.rate)
}

/// 形式 `head` の扱い。
///
/// # 契約
/// - 後: 知らない形式は、WAVEFORMATEXTENSIBLE でなければいつも [`Verdict::Foreign`]。WAVEFORMATEXTENSIBLE の続きが 22 バイトより短いか有効なビットが器より多いもの、[`consistent`] でない整数と浮動小数は [`Verdict::Invalid`]。整数の 8・16・24・32 ビットと浮動小数の 32 ビットは、有効なビットが 0 か器と同じ (32 ビットの器なら 24 も) なら [`Verdict::Direct`] @kani(dsound_wave_verdicts) @test(sake::guests dsformat::the_default_host_matches_windows)
#[must_use]
pub fn verdict(head: Head) -> Verdict {
    let (extra, valid) = head.extended.absent(Absent::Omitted, (EXTENSION, 0));
    if head.samples == Samples::Other && head.extended.is_none() {
        return Verdict::Foreign;
    }
    if extra < EXTENSION {
        return Verdict::Invalid;
    }
    let valid = if valid == 0 { head.bits } else { valid };
    if !consistent(head) {
        return if head.samples == Samples::Other { Verdict::Unmeasured } else { Verdict::Invalid };
    }
    if valid > head.bits {
        return Verdict::Invalid;
    }
    match (head.samples, head.bits, valid) {
        (Samples::Other, _, _) => Verdict::Foreign,
        (Samples::Integer, 16, 8) => Verdict::Narrowed,
        (Samples::Integer, 8, 8) | (Samples::Integer, 16, 16) | (Samples::Integer, 24 | 32, 24) | (Samples::Integer | Samples::Float, 32, 32) => match (head.samples, head.extended, head.channels) {
            (_, _, 1 | 2) | (_, Some(_), _) => Verdict::Direct,
            (Samples::Integer, None, _) => Verdict::Crowded,
            (Samples::Float | Samples::Other, None, _) => Verdict::Unmeasured,
        },
        (Samples::Integer | Samples::Float, _, _) => Verdict::Unmeasured,
    }
}

/// PCM の形式の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pcm {
    /// 周波数。
    pub rate: u32,
    /// チャンネル数。
    pub channels: u16,
    /// 一つの値のビットの数。
    pub bits: u16,
}

/// 読んだ形式。WAVEFORMATEX の欄と、cbSize の数だけの続き (PCM は続きを持たない)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Wave {
    /// 形式の番号。
    tag: u16,
    /// チャンネル数。
    pub channels: u16,
    /// 周波数。
    pub rate: u32,
    /// 一秒の平均のバイト数。
    average: u32,
    /// フレームのバイト数。
    pub align: u16,
    /// 一つの値の器のビットの数。
    pub bits: u16,
    /// 続きのバイト数 (cbSize)。
    extra: u16,
    /// 続きのバイト。
    extension: Box<[u8]>,
}

impl Wave {
    /// WAVEFORMATEX の 18 バイト `head` の続きのバイト数。PCM は cbSize を見ない。
    ///
    /// # 契約
    /// - 後: 形式の番号が PCM なら 0、他は cbSize @test(prop_a_wave_is_parsed_back)
    #[must_use]
    pub fn extension_len(head: &[u8; 18]) -> u16 {
        if u16_at(head, 0) == PCM { 0 } else { u16_at(head, 16) }
    }

    /// WAVEFORMATEX の 18 バイトと、[`Wave::extension_len`] の数の続きから形式を作る。
    ///
    /// # 契約
    /// - 後: 欄の値を持つ形式。[`Wave::bytes`] は PCM の cbSize を 0 にして同じバイトを返す @test(prop_a_wave_is_parsed_back) @test(sake::guests dsformat::the_default_host_matches_windows)
    #[must_use]
    pub fn parse(head: &[u8; 18], extension: Box<[u8]>) -> Wave {
        Wave {
            tag: u16_at(head, 0),
            channels: u16_at(head, 2),
            rate: u32_at(head, 4),
            average: u32_at(head, 8),
            align: u16_at(head, 12),
            bits: u16_at(head, 14),
            extra: Wave::extension_len(head),
            extension,
        }
    }

    /// 検査に使う値。
    ///
    /// # 契約
    /// - 後: 欄の値と、WAVEFORMATEXTENSIBLE なら続きのバイト数・有効なビット・GUID の示す値の意味。有効なビットは渡したまま @test(waves_are_judged_by_their_guid)
    #[must_use]
    pub fn head(&self) -> Head {
        let extended = (self.tag == EXTENSIBLE).then(|| (self.extra, u16_at(&self.extension, 0)));
        let kind = if self.tag != EXTENSIBLE {
            u32::from(self.tag)
        } else if self.extension.get(10..22) == Some(&SUBTYPE_TAIL[..]) {
            u32_at(&self.extension, 6)
        } else {
            0
        };
        let samples = if kind == u32::from(PCM) {
            Samples::Integer
        } else if kind == u32::from(FLOAT) {
            Samples::Float
        } else {
            Samples::Other
        };
        Head { samples, extended, channels: self.channels, rate: self.rate, average: self.average, align: self.align, bits: self.bits }
    }

    /// WAVE_FORMAT_PCM の形式。
    ///
    /// # 契約
    /// - 後: 周波数・チャンネル・ビットの数の PCM の 18 バイト @test(waves_are_judged_by_their_guid)
    #[must_use]
    pub fn pcm(Pcm { rate, channels, bits }: Pcm) -> Wave {
        let align = crate::clock::frame_size(channels, crate::clock::Depth(bits));
        Wave { tag: PCM, channels, rate, average: crate::clock::average(rate, align), align, bits, extra: 0, extension: Box::default() }
    }

    /// バッファの覚える形にする。
    ///
    /// # 契約
    /// - 後: [`Verdict::Narrowed`] の形式は有効なビットの PCM。WAVEFORMATEXTENSIBLE の整数と浮動小数の有効なビットの 0 は器のビットの数。他はそのまま @test(waves_are_kept_as_windows_reports_them) @test(sake::guests dsformat::the_default_host_matches_windows)
    #[must_use]
    pub fn kept(mut self) -> Wave {
        let head = self.head();
        if verdict(head) == Verdict::Narrowed {
            return Wave::pcm(Pcm { rate: self.rate, channels: self.channels, bits: 8 });
        }
        if head.samples != Samples::Other
            && matches!(head.extended, Some((_, 0)))
            && let Some(valid) = self.extension.get_mut(0..2)
        {
            valid.copy_from_slice(&self.bits.to_le_bytes());
        }
        self
    }

    /// GetFormat の返すバイト。
    ///
    /// # 契約
    /// - 後: 覚えた形式の全てのバイト @test(waves_are_kept_as_windows_reports_them)
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&self.tag.to_le_bytes());
        bytes.extend_from_slice(&self.channels.to_le_bytes());
        bytes.extend_from_slice(&self.rate.to_le_bytes());
        bytes.extend_from_slice(&self.average.to_le_bytes());
        bytes.extend_from_slice(&self.align.to_le_bytes());
        bytes.extend_from_slice(&self.bits.to_le_bytes());
        bytes.extend_from_slice(&self.extra.to_le_bytes());
        bytes.extend_from_slice(&self.extension);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::{Pcm, Samples, Verdict, Wave, verdict};

    /// 44100 Hz・2 チャンネル・16 ビットの器の WAVEFORMATEXTENSIBLE。`guid_end` は GUID の最後のバイト。
    fn extensible(valid: u16, kind: u8, guid_end: u8) -> Wave {
        let mut extension = valid.to_le_bytes().to_vec();
        extension.extend_from_slice(&[3, 0, 0, 0, kind, 0, 0, 0]);
        extension.extend_from_slice(&super::SUBTYPE_TAIL[..11]);
        extension.push(guid_end);
        Wave { tag: super::EXTENSIBLE, extra: super::EXTENSION, extension: extension.into_boxed_slice(), ..Wave::pcm(Pcm { rate: 44100, channels: 2, bits: 16 }) }
    }

    #[test]
    fn waves_are_judged_by_their_guid() {
        let plain = Wave::pcm(Pcm { rate: 22050, channels: 1, bits: 8 });
        assert_eq!(plain.bytes(), [1, 0, 1, 0, 0x22, 0x56, 0, 0, 0x22, 0x56, 0, 0, 1, 0, 8, 0, 0, 0]);
        assert_eq!((plain.head().samples, plain.head().extended), (Samples::Integer, None));
        let head = extensible(16, 3, 0x71).head();
        assert_eq!((head.samples, head.extended, head.channels, head.average), (Samples::Float, Some((22, 16)), 2, 176_400));
        assert_eq!(extensible(16, 1, 0).head().samples, Samples::Other);
    }

    #[test]
    fn waves_are_kept_as_windows_reports_them() {
        let whole = extensible(16, 1, 0x71);
        assert_eq!(verdict(whole.head()), Verdict::Direct);
        assert_eq!(whole.bytes().len(), 40);
        assert_eq!(extensible(0, 1, 0x71).kept(), whole);
        assert_eq!(whole.clone().kept(), whole);
        assert_eq!(extensible(8, 1, 0x71).kept(), Wave::pcm(Pcm { rate: 44100, channels: 2, bits: 8 }));
    }

    proptest::proptest! {
        #[test]
        fn prop_a_wave_is_parsed_back(tag in proptest::prelude::any::<u16>(), rest in proptest::array::uniform16(0u8..), extension in proptest::collection::vec(0u8.., 0..40)) {
            let mut head = [0u8; 18];
            head[..2].copy_from_slice(&tag.to_le_bytes());
            head[2..].copy_from_slice(&rest);
            let length = usize::from(Wave::extension_len(&head));
            let extension: Box<[u8]> = extension.into_iter().cycle().chain(std::iter::repeat(0)).take(length).collect();
            let wave = Wave::parse(&head, extension.clone());
            let bytes = wave.bytes();
            proptest::prop_assert_eq!(&bytes[..16], &head[..16]);
            proptest::prop_assert_eq!(&bytes[18..], &extension[..]);
            proptest::prop_assert_eq!(wave.head().channels, wave.channels);
        }
    }
}
