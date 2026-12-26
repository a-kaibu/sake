//! PCM の形式と、時間とバイトの換算。

use sake_num::Clamped;
use sake_save::Save;

/// 一秒のナノ秒。
const NANOS: u128 = 1_000_000_000;

/// 一サンプルの表し方 (番号はホストへ渡す形式と同じ)。PCM の形式は 8 ビットと 16 ビットだけを作る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Sample {
    /// 0x80 を無音とする符号無しの 8 ビット。
    #[save(1)]
    Unsigned8,
    /// 符号付きの 16 ビット (小さい端から)。
    #[save(2)]
    Signed16,
    /// 1.0 を最大の振幅とする単精度の浮動小数点 (小さい端から)。
    #[save(3)]
    Float32,
}

impl Sample {
    /// 一サンプルのバイト数。
    #[must_use]
    pub const fn bytes(self) -> u16 {
        match self {
            Sample::Unsigned8 => 1,
            Sample::Signed16 => 2,
            Sample::Float32 => 4,
        }
    }
}

/// PCM の形式 (作るときに確かめる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pcm {
    #[save(1)]
    rate: u32,
    #[save(2)]
    channels: u16,
    #[save(3)]
    sample: Sample,
    #[save(4)]
    block: u16,
}

/// WAVEFORMATEX の拒み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatError {
    /// Windows が WAVERR_BADFORMAT で拒む形式。
    Bad,
    /// 3 チャンネル以上 (sake はまだ鳴らさない形式)。
    ManyChannels,
}

/// WAVEFORMATEX の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaveFormat {
    /// wFormatTag。
    pub tag: u16,
    /// nChannels。
    pub channels: u16,
    /// nSamplesPerSec。
    pub rate: u32,
    /// nAvgBytesPerSec。
    pub avg: u32,
    /// nBlockAlign。
    pub block: u16,
    /// wBitsPerSample。
    pub bits: u16,
}

/// WAVE_FORMAT_PCM。
const WAVE_FORMAT_PCM: u16 = 1;

impl Pcm {
    /// WAVEFORMATEX の値から。
    ///
    /// # 契約
    /// - 拒む: PCM でない、チャンネルか周波数が 0、8・16 以外のビット数、ブロックか平均のバイト数が形式と合わなければ `Bad`。3 チャンネル以上は `ManyChannels` @test(formats_are_checked)
    /// - 後: その形式 @test(formats_are_checked)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn new(WaveFormat { tag, channels, rate, avg, block, bits }: WaveFormat) -> Result<Pcm, FormatError> {
        if tag != WAVE_FORMAT_PCM || channels == 0 || rate == 0 {
            return Err(FormatError::Bad);
        }
        let sample = match bits {
            8 => Sample::Unsigned8,
            16 => Sample::Signed16,
            _ => return Err(FormatError::Bad),
        };
        if channels > 2 {
            return Err(FormatError::ManyChannels);
        }
        let expected = channels.checked_mul(sample.bytes()).ok_or(FormatError::Bad)?;
        if block != expected || u64::from(avg) != u64::from(rate).saturating_mul(u64::from(block)) {
            return Err(FormatError::Bad);
        }
        Ok(Pcm { rate, channels, sample, block })
    }

    /// サンプリング周波数。
    ///
    /// # 契約
    /// - 後: サンプリング周波数 @test(playing_position_is_whole_frames_of_elapsed_time)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn rate(self) -> u32 {
        self.rate
    }

    /// チャンネル数。
    ///
    /// # 契約
    /// - 後: チャンネル数 @test(the_device_follows_the_clock)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn channels(self) -> u16 {
        self.channels
    }

    /// 一サンプルのビット数。
    ///
    /// # 契約
    /// - 後: 一サンプルのビット数 @test(the_device_follows_the_clock)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn bits(self) -> u16 {
        self.sample.bytes().saturating_mul(8)
    }

    /// 一サンプルの表し方。
    #[must_use]
    pub const fn sample(self) -> Sample {
        self.sample
    }

    /// 一フレームのバイト数。
    ///
    /// # 契約
    /// - 後: 一フレームのバイト数 (チャンネル数 × ビット数 / 8) @test(playing_position_is_whole_frames_of_elapsed_time)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub const fn block(self) -> u16 {
        self.block
    }

    /// `nanos` の間に消費するバイト数 (整数のフレーム)。
    #[must_use]
    pub fn bytes_in(self, nanos: u64) -> u64 {
        let frames = u128::from(nanos).saturating_mul(u128::from(self.rate)) / NANOS;
        u64::clamped(frames.saturating_mul(u128::from(self.block)))
    }

    /// `bytes` を消費し終えるまでのナノ秒 (切り上げ)。
    #[must_use]
    pub fn nanos_for(self, bytes: u64) -> u64 {
        let frames = u128::from(bytes).div_ceil(u128::from(self.block));
        let nanos = frames.saturating_mul(NANOS).div_ceil(u128::from(self.rate));
        u64::clamped(nanos)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Pcm, WaveFormat};

    proptest! {
        /// ある量を鳴らし終える時間が経てば、その量を含む整数のフレームが鳴っていて、1 ナノ秒前には鳴り終えていない。
        #[test]
        fn time_and_bytes_agree(rate in 1..200_000_u32, stereo in any::<bool>(), wide in any::<bool>(), bytes in 1..10_000_000_u64) {
            let (channels, bits): (u16, u16) = (if stereo { 2 } else { 1 }, if wide { 16 } else { 8 });
            let block = channels.saturating_mul(bits / 8);
            let pcm = Pcm::new(WaveFormat { tag: 1, channels, rate, avg: rate.saturating_mul(u32::from(block)), block, bits }).unwrap();
            let nanos = pcm.nanos_for(bytes);
            let played = pcm.bytes_in(nanos);
            prop_assert!(played >= bytes && played.is_multiple_of(u64::from(block)), "{played} {bytes}");
            prop_assert!(pcm.bytes_in(nanos.saturating_sub(1)) < bytes);
        }
    }
}
