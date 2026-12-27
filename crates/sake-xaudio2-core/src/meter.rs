//! 音量メーター (CreateAudioVolumeMeter) の計算: 受ける形式、拍ごとの最も大きい絶対値と二乗の平均の平方根、参照の数と lock の状態。
//! 決まりは全て Windows の xaudio2_9.dll の答え (guest/xaudiometer.golden)。

mod holder;
pub use self::holder::{Meter, Unreadable};
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::format::{EXTENSIBLE, mask_of};
use crate::units::{Channels, Rate};

/// WAVE_FORMAT_PCM と違う、単精度の形式のタグ。
const IEEE_FLOAT: u16 = 3;
/// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {00000003-0000-0010-8000-00AA00389B71}。
const FLOAT_SUBTYPE: [u8; 16] = [3, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71];
/// 音を通す拍が無い時の最も大きい絶対値 (lock の後に 0 拍を渡した時の答え)。
const EMPTY_PEAK: u32 = 0xFFC0_0000;

/// 尋ねた形式 (WAVEFORMATEX か WAVEFORMATEXTENSIBLE) の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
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
    /// 拡張形式の後ろの欄。
    pub extended: Option<Extended>,
}

/// WAVEFORMATEXTENSIBLE の後ろの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extended {
    /// cbSize。
    pub extra: u16,
    /// dwChannelMask。
    pub mask: u32,
    /// SubFormat。
    pub subtype: [u8; 16],
}

impl Asked {
    /// 単精度の形式か。
    fn float(self) -> bool {
        let tagged = match self.extended {
            Some(extended) => self.tag == EXTENSIBLE && extended.subtype == FLOAT_SUBTYPE,
            None => self.tag == IEEE_FLOAT,
        };
        tagged && self.bits == 32
    }
}

/// 効果のもう一方の側の形式のうち、形式を比べる欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Other {
    /// nChannels。
    pub channels: u16,
    /// nSamplesPerSec。
    pub rate: u32,
}

/// 形式を尋ねた答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support {
    /// 受ける。
    Supported,
    /// E_INVALIDARG。
    Invalid,
    /// XAPO_E_FORMAT_UNSUPPORTED と、近い形式の WAVEFORMATEXTENSIBLE のバイト列。
    Nearest(Vec<u8>),
    /// Windows で測っていない形式。
    Unmeasured,
}

/// 尋ねた形式 `asked` を、もう一方の側が `other` の時に受けるか。
///
/// # 契約
/// - 後: 単精度で 1 から 64 チャンネル、1000 から 200000 Hz の形式は、チャンネルの数と周波数がもう一方と同じなら受ける @test(a_valid_format_is_accepted_only_when_it_matches)
#[must_use]
pub fn supports(asked: Asked, other: Other) -> Support {
    let unmeasured = asked.extended.is_some_and(|extended| extended.extra != 22);
    if unmeasured {
        return Support::Unmeasured;
    }
    if asked.channels == 0 || (asked.tag == IEEE_FLOAT && asked.bits != 32) {
        return Support::Invalid;
    }
    let channels = Channels::new(u32::from(asked.channels));
    let rate = Rate::new(asked.rate);
    let (channels, rate) = if asked.float() && channels.is_some() && rate.is_some() {
        if asked.channels == other.channels && asked.rate == other.rate {
            return Support::Supported;
        }
        (other.channels, other.rate)
    } else {
        (asked.channels.clamp(1, 64), asked.rate.clamp(1_000, 200_000))
    };
    Support::Nearest(nearest(asked, Other { channels, rate }))
}

/// 尋ねた形式 `asked` に近い形式。平均と nBlockAlign は尋ねた値のまま、配置は尋ねた形式のもの。
fn nearest(asked: Asked, fixed: Other) -> Vec<u8> {
    let (extra, mask) = match asked.extended {
        Some(extended) => (extended.extra, extended.mask),
        None => (22, Channels::new(u32::from(asked.channels)).and_then(mask_of).absent(Absent::NotFound, 0)),
    };
    let mut bytes = Vec::with_capacity(crate::xapo::FORMAT_BYTES);
    bytes.extend(EXTENSIBLE.to_le_bytes());
    bytes.extend(fixed.channels.to_le_bytes());
    bytes.extend(fixed.rate.to_le_bytes());
    bytes.extend(asked.average.to_le_bytes());
    bytes.extend(asked.align.to_le_bytes());
    bytes.extend(32u16.to_le_bytes());
    bytes.extend(extra.to_le_bytes());
    bytes.extend(32u16.to_le_bytes());
    bytes.extend(mask.to_le_bytes());
    bytes.extend(FLOAT_SUBTYPE);
    bytes
}

/// LockForProcess が二つの形式を受けるか: 両方が受けられる単精度で、チャンネルの数が同じ。
///
/// # 契約
/// - 後: 周波数は違ってよい @test(lock_takes_float_formats_of_the_same_width)
#[must_use]
pub fn lockable(input: Asked, output: Asked) -> bool {
    let fits = |asked: Asked| asked.float() && Channels::new(u32::from(asked.channels)).is_some() && Rate::new(asked.rate).is_some();
    fits(input) && fits(output) && input.channels == output.channels
}

/// 一つのチャンネルの値 (単精度のビット)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Level {
    /// 最も大きい絶対値。数でない値は比べて残らない。
    #[save(1)]
    pub peak: u32,
    /// 二乗の和を単精度で順に足し、lock した最大の拍数で割った平方根。
    #[save(2)]
    pub rms: u32,
}

/// lock した時の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Locked {
    /// チャンネルの数。
    #[save(1)]
    pub channels: u16,
    /// 一拍の最大の拍数。
    #[save(2)]
    pub frames: u32,
}

/// 交互に並んだ単精度の標本 `samples` の、チャンネルごとの値。割る数は `locked` の最大の拍数。
///
/// # 契約
/// - 後: 拍が無ければ最も大きい絶対値は 0xFFC00000、平方根は 0 @test(levels_are_the_peak_and_root_mean_square)
#[must_use]
pub fn measure(samples: &[u8], locked: Locked) -> Vec<Level> {
    let width = usize::from(locked.channels.max(1));
    let (words, _) = samples.as_chunks::<4>();
    let mut levels = Vec::with_capacity(width);
    for channel in 0..width {
        let mut peak = 0.0_f32;
        let mut sum = 0.0_f32;
        let mut first_nan = None;
        let mut frames = 0_usize;
        for word in words.iter().skip(channel).step_by(width) {
            let value = f32::from_le_bytes(*word);
            frames = frames.saturating_add(1);
            if value.abs() > peak {
                peak = value.abs();
            }
            if value.is_nan() && first_nan.is_none() {
                first_nan = Some(value.to_bits() | 0x0040_0000);
            }
            sum += value * value;
        }
        let rms = first_nan.absent(Absent::NotFound, (sum / divisor(locked.frames)).sqrt().to_bits());
        let peak = if frames == 0 { EMPTY_PEAK } else { peak.to_bits() };
        levels.push(Level { peak, rms: if frames == 0 { 0 } else { rms } });
    }
    levels
}

/// XAPO_REGISTRATION_PROPERTIES: CLSID、名前と著作権 (WCHAR 256 個ずつ)、版 1.0、旗 0x3F、入出力のバッファの数。
///
/// # 契約
/// - 後: 1068 バイト @test(registration_has_the_measured_layout)
#[must_use]
pub fn registration() -> Vec<u8> {
    let mut bytes = vec![0x66, 0xB1, 0xC3, 0x4F, 0x2A, 0x97, 0xCF, 0x40, 0xBC, 0x37, 0x7D, 0xB0, 0x3D, 0xB2, 0xFB, 0xA3];
    for text in ["VolumeMeter", "Copyright (c) Microsoft Corporation"] {
        let field = text.encode_utf16().chain(std::iter::repeat(0)).take(256);
        bytes.extend(field.flat_map(u16::to_le_bytes));
    }
    for word in [1_u32, 0, 0x3F, 1, 1, 1, 1] {
        bytes.extend(word.to_le_bytes());
    }
    bytes
}

/// 割る数の単精度の値 (一番近い値)。
fn divisor(frames: u32) -> f32 {
    let [a, b, c, d] = frames.to_be_bytes();
    f32::from(u16::from_be_bytes([a, b])) * 65_536.0 + f32::from(u16::from_be_bytes([c, d]))
}
