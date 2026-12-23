//! 音のバッファに据える形式 (WAVEFORMATEX と WAVEFORMATEXTENSIBLE) の検査と、GetFormat が返すバイト。
//!
//! Windows 実機 (guest/dsformat.golden) で測った規則:
//! - PCM・浮動小数・WAVEFORMATEXTENSIBLE の PCM と浮動小数は、フレームの大きさ・平均のバイト数・周波数 (100 から 200000)・ビットの数が
//!   合わなければ、協調レベルを見る前に E_INVALIDARG。WAVEFORMATEXTENSIBLE は続きが 22 バイトより短いか、有効なビットが器より多くても同じ。
//! - 一次バッファは、知らない形式も中身を見ずに覚える。3 チャンネル以上の PCM は WAVEFORMATEXTENSIBLE でなければ DSERR_ALLOCATED。
//!   16 ビットの器の 8 ビットの PCM は、8 ビットの PCM の形式に直して覚える。
//! - 二次バッファは、知らない形式には NULL を書いて E_NOTIMPL、3 チャンネル以上の PCM と 16 ビットの器の 8 ビットには NULL を書いて E_INVALIDARG。
//! - 覚えた形式は、PCM なら cbSize を 0 にし、有効なビットの 0 は器のビットの数にする。他は渡したバイトのまま。

use super::Dsound;
use super::api::{dread, u16_at, u32_at};
use crate::end::End;
use crate::win::ctx::Ctx;

/// WAVE_FORMAT_PCM。
const PCM: u16 = 1;
/// WAVE_FORMAT_IEEE_FLOAT。
const FLOAT: u16 = 3;
/// WAVE_FORMAT_EXTENSIBLE。
const EXTENSIBLE: u16 = 0xFFFE;
/// WAVEFORMATEX のバイト数。
const HEAD: u32 = 18;
/// WAVEFORMATEXTENSIBLE の、WAVEFORMATEX に続くバイト数。
const EXTENSION: u16 = 22;
/// KSDATAFORMAT_SUBTYPE の、形式の番号 (先頭の 4 バイト) に続くバイト。
const SUBTYPE_TAIL: [u8; 12] = [0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71];

/// 音の値の意味: 形式の番号と、WAVEFORMATEXTENSIBLE ならその GUID で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Samples {
    /// 整数。
    Integer,
    /// 浮動小数。
    Float,
    /// 他 (圧縮した形式と知らない番号)。
    Other,
}

/// 検査に使う形式の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Head {
    /// 値の意味。
    pub(super) samples: Samples,
    /// WAVEFORMATEXTENSIBLE なら、続きのバイト数と有効なビットの数。
    pub(super) extended: Option<(u16, u16)>,
    /// チャンネル数。
    pub(super) channels: u16,
    /// 周波数。
    pub(super) rate: u32,
    /// 一秒の平均のバイト数。
    pub(super) average: u32,
    /// フレームのバイト数。
    pub(super) align: u16,
    /// 一つの値の器のビットの数。
    pub(super) bits: u16,
}

/// 形式の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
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
///
/// 篩型で絞らない: 値はどれでも (合わなければ偽)
#[flux_rs::spec(fn(Head) -> bool)]
pub(super) fn consistent(head: Head) -> bool {
    head.channels != 0
        && head.bits.is_multiple_of(8)
        && u32::from(head.align) == u32::from(head.channels).saturating_mul(u32::from(head.bits >> 3))
        && u64::from(head.average) == u64::from(head.rate).saturating_mul(u64::from(head.align))
        && (100..=200_000).contains(&head.rate)
}

/// 形式 `head` の扱い。
///
/// # 契約
/// - 後: 知らない形式は、WAVEFORMATEXTENSIBLE でなければいつも [`Verdict::Foreign`]。WAVEFORMATEXTENSIBLE の続きが 22 バイトより短いか有効なビットが器より多いもの、[`consistent`] でない整数と浮動小数は [`Verdict::Invalid`]。整数の 8・16・24・32 ビットと浮動小数の 32 ビットは、有効なビットが 0 か器と同じ (32 ビットの器なら 24 も) なら [`Verdict::Direct`] @kani(dsound_wave_verdicts) @test(sake::guests dsformat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (全ての組に扱いがある)
#[flux_rs::spec(fn(Head) -> Verdict)]
pub(super) fn verdict(head: Head) -> Verdict {
    let (extra, valid) = match head.extended {
        Some(extension) => extension,
        None => (EXTENSION, 0),
    };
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

/// 読んだ形式。WAVEFORMATEX の欄と、cbSize の数だけの続き (PCM は続きを持たない)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Wave {
    /// 形式の番号。
    tag: u16,
    /// チャンネル数。
    pub(super) channels: u16,
    /// 周波数。
    pub(super) rate: u32,
    /// 一秒の平均のバイト数。
    average: u32,
    /// フレームのバイト数。
    pub(super) align: u16,
    /// 一つの値の器のビットの数。
    pub(super) bits: u16,
    /// 続きのバイト数 (cbSize)。
    extra: u16,
    /// 続きのバイト。
    extension: Box<[u8]>,
}

impl Wave {
    /// ゲストの番地 `at` の形式を読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `End`
    /// - 後: 形式の番号が PCM なら WAVEFORMATEX の 18 バイト (cbSize は 0)、他は cbSize の数だけの続きまで @test(sake::guests dsformat::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
    #[flux_rs::spec(fn(&mut Ctx<Dsound>, &str, u32) -> Result<Wave, End>)]
    pub(super) fn read(ctx: &mut Ctx<'_, '_, Dsound>, api: &'static str, at: u32) -> Result<Wave, End> {
        let head = dread(ctx, api, at, HEAD)?;
        let tag = u16_at(&head, 0);
        let extra = if tag == PCM { 0 } else { u16_at(&head, 16) };
        let extension = dread(ctx, api, at.wrapping_add(HEAD), u32::from(extra))?;
        Ok(Wave {
            tag,
            channels: u16_at(&head, 2),
            rate: u32_at(&head, 4),
            average: u32_at(&head, 8),
            align: u16_at(&head, 12),
            bits: u16_at(&head, 14),
            extra,
            extension: extension.into_boxed_slice(),
        })
    }

    /// 検査に使う値。
    ///
    /// # 契約
    /// - 後: 欄の値と、WAVEFORMATEXTENSIBLE なら続きのバイト数・有効なビット・GUID の示す値の意味。有効なビットは渡したまま @test(waves_are_judged_by_their_guid)
    #[must_use]
    #[flux_rs::spec(fn(&Wave) -> Head)]
    pub(super) fn head(&self) -> Head {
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
    ///
    /// 篩型で絞らない: 値はどれでも (フレームと平均は飽和で計算する)
    #[flux_rs::spec(fn(u32, u16, u16) -> Wave)]
    pub(super) fn pcm(rate: u32, channels: u16, bits: u16) -> Wave {
        let align = channels.saturating_mul(bits >> 3);
        Wave { tag: PCM, channels, rate, average: rate.saturating_mul(u32::from(align)), align, bits, extra: 0, extension: Box::default() }
    }

    /// バッファの覚える形にする。
    ///
    /// # 契約
    /// - 後: [`Verdict::Narrowed`] の形式は有効なビットの PCM。WAVEFORMATEXTENSIBLE の整数と浮動小数の有効なビットの 0 は器のビットの数。他はそのまま @test(waves_are_kept_as_windows_reports_them) @test(sake::guests dsformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Wave) -> Wave)]
    pub(super) fn kept(mut self) -> Wave {
        let head = self.head();
        if verdict(head) == Verdict::Narrowed {
            return Wave::pcm(self.rate, self.channels, 8);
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
    ///
    /// 篩型で絞らない: 欄の値はどれでも (そのまま並べる)
    #[must_use]
    #[flux_rs::spec(fn(&Wave) -> Vec<u8>)]
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(crate::guest::host_len(HEAD).saturating_add(self.extension.len()));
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
    use super::{Samples, Verdict, Wave, verdict};

    /// 44100 Hz・2 チャンネル・16 ビットの器の WAVEFORMATEXTENSIBLE。`guid_end` は GUID の最後のバイト。
    fn extensible(valid: u16, kind: u8, guid_end: u8) -> Wave {
        let mut extension = valid.to_le_bytes().to_vec();
        extension.extend_from_slice(&[3, 0, 0, 0, kind, 0, 0, 0]);
        extension.extend_from_slice(&super::SUBTYPE_TAIL[..11]);
        extension.push(guid_end);
        Wave { tag: super::EXTENSIBLE, extra: super::EXTENSION, extension: extension.into_boxed_slice(), ..Wave::pcm(44100, 2, 16) }
    }

    #[test]
    fn waves_are_judged_by_their_guid() {
        let plain = Wave::pcm(22050, 1, 8);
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
        assert_eq!(extensible(8, 1, 0x71).kept(), Wave::pcm(44100, 2, 8));
    }
}
