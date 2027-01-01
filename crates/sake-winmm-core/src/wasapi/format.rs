//! WASAPI の音の形式 (WAVEFORMATEX・WAVEFORMATEXTENSIBLE): 混ぜる形式、共有モードの受け入れ、ホストへ渡す 16 ビットへの直し。
//!
//! sake の出力の終端が混ぜる形式は、Windows の共有モードの標準の 48000 Hz・2 チャンネル・32 ビットの浮動小数点。受け入れは同じ混ぜる
//! 形式の Windows 実機 (guest/wasapiclient.golden) で測った: 周波数とチャンネルの数が混ぜる形式と同じなら、整数の 8・16・24・32 ビットと
//! 浮動小数点の 32 ビットをどれも受け、違えば受けない。

use sake_save::Save;

/// 混ぜる形式のサンプリング周波数。
pub const RATE: u32 = 48_000;
/// 混ぜる形式のチャンネルの数。
pub const CHANNELS: u16 = 2;
/// WAVEFORMATEX の大きさ。
pub const PLAIN_LEN: usize = 18;
/// WAVEFORMATEXTENSIBLE の、WAVEFORMATEX の後の大きさ (cbSize)。
pub const EXTRA_LEN: u16 = 22;
/// WAVE_FORMAT_PCM。
const TAG_PCM: u16 = 1;
/// WAVE_FORMAT_IEEE_FLOAT。
const TAG_FLOAT: u16 = 3;
/// WAVE_FORMAT_EXTENSIBLE。
const TAG_EXTENSIBLE: u16 = 0xFFFE;
/// SPEAKER_FRONT_LEFT と SPEAKER_FRONT_RIGHT。
const FRONT: u32 = 3;
/// KSDATAFORMAT_SUBTYPE_* の、先頭の 2 バイト (WAVE_FORMAT の番号) の後。
const SUBTYPE_TAIL: [u8; 14] = [0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];

/// Windows で測っていない形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

/// 一つのサンプルの表し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Sample {
    /// 符号の無い 8 ビット。
    Eight,
    /// 符号の付いた 16 ビット。
    Sixteen,
    /// 符号の付いた 24 ビット。
    TwentyFour,
    /// 符号の付いた 32 ビット。
    ThirtyTwo,
    /// 32 ビットの浮動小数点。
    Float,
}

impl Sample {
    /// WAVE_FORMAT の番号 `tag` と `bits` ビットの表し方。
    ///
    /// # 契約
    /// - 拒む: 測っていない組は `None`
    /// - 後: 番号 1 の 8・16・24・32 ビットと、番号 3 の 32 ビット @kani(wasapi_verdicts)
    const fn of(tag: u16, bits: u16) -> Option<Sample> {
        match (tag, bits) {
            (TAG_PCM, 8) => Some(Sample::Eight),
            (TAG_PCM, 16) => Some(Sample::Sixteen),
            (TAG_PCM, 24) => Some(Sample::TwentyFour),
            (TAG_PCM, 32) => Some(Sample::ThirtyTwo),
            (TAG_FLOAT, 32) => Some(Sample::Float),
            _ => None,
        }
    }

    /// 一つのサンプルのバイト数。
    ///
    /// # 契約
    /// - 後: 1 から 4 @kani(wasapi_verdicts)
    #[flux_rs::sig(fn(Sample) -> u16{v: v >= 1 && v <= 4})]
    const fn width(self) -> u16 {
        match self {
            Sample::Eight => 1,
            Sample::Sixteen => 2,
            Sample::TwentyFour => 3,
            Sample::ThirtyTwo | Sample::Float => 4,
        }
    }

    /// サンプルの並び `bytes` を、符号の付いた 16 ビットの並びに直す (足りない終わりのサンプルは捨てる)。
    ///
    /// # 契約
    /// - 後: サンプルごとの、上の 16 ビット (浮動小数点は [`narrowed`]) @test(every_sample_shape_is_narrowed_to_sixteen_bits)
    #[must_use]
    pub fn sixteen(self, bytes: &[u8]) -> Vec<u8> {
        match self {
            Sample::Eight => bytes.iter().flat_map(|sample| [0, sample ^ 0x80]).collect(),
            Sample::Sixteen => bytes.to_vec(),
            Sample::TwentyFour => bytes.as_chunks::<3>().0.iter().flat_map(|[_, low, high]| [*low, *high]).collect(),
            Sample::ThirtyTwo => bytes.as_chunks::<4>().0.iter().flat_map(|[_, _, low, high]| [*low, *high]).collect(),
            Sample::Float => bytes.as_chunks::<4>().0.iter().flat_map(|sample| narrowed(u32::from_le_bytes(*sample)).to_le_bytes()).collect(),
        }
    }
}

/// 32 ビットの浮動小数点のビット `bits` が表す -1 から 1 の値の、16 ビットの値。
///
/// # 契約
/// - 後: 32768 倍して最も近い整数 (半分は 0 から遠い方) へ丸め、16 ビットの範囲へ詰めた値。数でない値は 0 @kani(wasapi_narrowed)
pub(super) fn narrowed(bits: u32) -> i16 {
    let exponent = (bits >> 23) & 0xFF;
    let fraction = bits & 0x7F_FFFF;
    if exponent == 0xFF && fraction != 0 {
        return 0;
    }
    // 値は (0x80_0000 | fraction) * 2^(exponent - 150)。32768 倍すると右へ 135 - exponent ビットずらした数になる。
    let size = match 135u32.checked_sub(exponent) {
        Some(shift @ 9..=25) => {
            let whole = fraction | 0x80_0000;
            let half = 1u32.unbounded_shl(shift.saturating_sub(1));
            whole.saturating_add(half).unbounded_shr(shift)
        }
        Some(26..) => 0,
        Some(..=8) | None => 0x8000,
    };
    let value = if bits >> 31 == 0 { size.min(0x7FFF) } else { 0u32.wrapping_sub(size) };
    let [low, high, _, _] = value.to_le_bytes();
    i16::from_le_bytes([low, high])
}

/// ゲストの渡した形式の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Shape {
    /// WAVE_FORMAT の番号 (WAVEFORMATEXTENSIBLE なら SubFormat の番号)。
    tag: u16,
    /// nChannels。
    channels: u16,
    /// nSamplesPerSec。
    rate: u32,
    /// nAvgBytesPerSec。
    average: u32,
    /// nBlockAlign。
    align: u16,
    /// wBitsPerSample。
    bits: u16,
    /// 使うビットの数とチャンネルの位置 (WAVEFORMATEXTENSIBLE だけ)。
    extension: Option<(u16, u32)>,
}

/// 溜まりと区画の、一つのフレームの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Layout {
    /// サンプルの表し方。
    pub sample: Sample,
    /// チャンネルの数。
    pub channels: u16,
}

impl Layout {
    /// 混ぜる形式と同じチャンネルの数の、`sample` の形。
    ///
    /// # 契約
    /// - 後: チャンネルの数は [`CHANNELS`] @test(frames_have_whole_bytes)
    #[must_use]
    pub const fn mixed(sample: Sample) -> Layout {
        Layout { sample, channels: CHANNELS }
    }

    /// `frames` フレームのバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: フレームの数と一つのフレームのバイト数の積 @test(frames_have_whole_bytes)
    #[must_use]
    pub fn bytes(self, frames: u32) -> Option<u32> {
        frames.checked_mul(u32::from(self.sample.width()).saturating_mul(u32::from(self.channels)))
    }
}

/// 形式への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 受け入れる。
    Accepted(Sample),
    /// 周波数かチャンネルの数が混ぜる形式と違う。
    Different,
    /// 欄が互いに食い違う。
    Broken,
}

impl Shape {
    /// WAVEFORMATEX の 18 バイト `plain` と、cbSize が 22 以上の WAVEFORMATEXTENSIBLE なら後の 22 バイト `extra` の形式。
    ///
    /// # 契約
    /// - 拒む: KSDATAFORMAT_SUBTYPE の決まった形でない SubFormat と、後の欄の無い WAVEFORMATEXTENSIBLE は `None`
    /// - 後: 欄の値 @test(the_mix_format_reads_back_as_an_accepted_float)
    #[must_use]
    pub fn read(plain: &[u8; PLAIN_LEN], extra: Option<&[u8; 22]>) -> Option<Shape> {
        let [t0, t1, c0, c1, r0, r1, r2, r3, a0, a1, a2, a3, l0, l1, b0, b1, _, _] = *plain;
        let mut shape = Shape {
            tag: u16::from_le_bytes([t0, t1]),
            channels: u16::from_le_bytes([c0, c1]),
            rate: u32::from_le_bytes([r0, r1, r2, r3]),
            average: u32::from_le_bytes([a0, a1, a2, a3]),
            align: u16::from_le_bytes([l0, l1]),
            bits: u16::from_le_bytes([b0, b1]),
            extension: None,
        };
        if shape.tag == TAG_EXTENSIBLE {
            let [v0, v1, m0, m1, m2, m3, s0, s1, e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11, e12, e13] = extra?;
            if [*e0, *e1, *e2, *e3, *e4, *e5, *e6, *e7, *e8, *e9, *e10, *e11, *e12, *e13] != SUBTYPE_TAIL {
                return None;
            }
            shape.tag = u16::from_le_bytes([*s0, *s1]);
            shape.extension = Some((u16::from_le_bytes([*v0, *v1]), u32::from_le_bytes([*m0, *m1, *m2, *m3])));
        }
        Some(shape)
    }

    /// 共有モードの答え。
    ///
    /// # 契約
    /// - 拒む: 測っていないサンプルの表し方・使うビットの数・チャンネルの位置は [`Unmeasured`]
    /// - 後: フレームの大きさか一秒のバイト数が他の欄と合わなければ `Broken`、周波数かチャンネルの数が混ぜる形式と違えば `Different`、他は `Accepted` @kani(wasapi_verdicts) @test(sake::guests wasapiclient::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 測っていない形式。
    pub fn verdict(self) -> Result<Verdict, Unmeasured> {
        let sample = Sample::of(self.tag, self.bits).ok_or(Unmeasured)?;
        if self.extension.is_some_and(|(valid, _)| valid != self.bits) || self.channels == 0 || self.rate == 0 {
            return Err(Unmeasured);
        }
        let align = u32::from(self.channels).saturating_mul(u32::from(sample.width()));
        if u32::from(self.align) != align || Some(self.average) != self.rate.checked_mul(align) {
            return Ok(Verdict::Broken);
        }
        if (self.rate, self.channels) != (RATE, CHANNELS) {
            return Ok(Verdict::Different);
        }
        match self.extension {
            None | Some((_, 0 | FRONT)) => Ok(Verdict::Accepted(sample)),
            Some(_) => Err(Unmeasured),
        }
    }
}

/// 混ぜる形式の WAVEFORMATEXTENSIBLE の 40 バイト。
///
/// # 契約
/// - 後: 48000 Hz・2 チャンネル・32 ビットの浮動小数点で、位置は前の左右 @test(sake::guests wasapiclient::the_default_host_matches_windows) @test(the_mix_format_reads_back_as_an_accepted_float)
#[must_use]
pub fn mix() -> Vec<u8> {
    let align = u32::from(Sample::Float.width().saturating_mul(CHANNELS));
    let mut bytes = Vec::with_capacity(40);
    bytes.extend_from_slice(&TAG_EXTENSIBLE.to_le_bytes());
    bytes.extend_from_slice(&CHANNELS.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&RATE.saturating_mul(align).to_le_bytes());
    bytes.extend_from_slice(&[8, 0, 32, 0]);
    bytes.extend_from_slice(&EXTRA_LEN.to_le_bytes());
    bytes.extend_from_slice(&[32, 0]);
    bytes.extend_from_slice(&FRONT.to_le_bytes());
    bytes.extend_from_slice(&TAG_FLOAT.to_le_bytes());
    bytes.extend_from_slice(&SUBTYPE_TAIL);
    bytes
}

mod converted;
pub use self::converted::Converted;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
