//! 効果 (XAPO) に渡す形式と標本の並べ方。

use sake_num::{Absent, Clamped as _, OrAbsent as _};

use crate::format::{EXTENSIBLE, mask_of};
use crate::units::Channels;

/// WAVEFORMATEXTENSIBLE の大きさ。
pub const FORMAT_BYTES: usize = 40;

/// ゲストのヒープに取った作業場の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
#[save(transparent)]
pub struct Block(pub u32);

impl Block {
    /// 作業場の `offset` バイト目の番地。
    #[must_use]
    pub const fn at(self, offset: u32) -> u32 {
        self.0.wrapping_add(offset)
    }
}

/// `channels` チャンネルの `frames` 拍の、交互の単精度の標本の並び。
#[derive(Clone, Copy, Debug)]
pub struct Interleaved {
    /// 拍数。
    pub frames: u32,
    /// チャンネルの数。
    pub channels: u16,
}

impl Interleaved {
    /// バイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: 拍数とチャンネルの数と 4 の積 @test(an_interleaved_block_is_four_bytes_a_sample)
    #[must_use]
    pub fn bytes(self) -> Option<u32> {
        self.frames.checked_mul(4)?.checked_mul(u32::from(self.channels))
    }
}

/// XAUDIO2_EFFECT_DESCRIPTOR の大きさ。
const DESCRIPTOR: u32 = 12;

/// `count` 個の XAUDIO2_EFFECT_DESCRIPTOR のバイトの数。
#[must_use]
pub const fn descriptor_bytes(count: u32) -> u32 {
    count.saturating_mul(DESCRIPTOR)
}

/// 並んだ XAUDIO2_EFFECT_DESCRIPTOR の、pEffect と InitialState と OutputChannels。
#[must_use]
pub fn descriptors(bytes: &[u8]) -> Vec<[u32; 3]> {
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    words.as_chunks::<3>().0.to_vec()
}

/// HRESULT が成功か。
#[must_use]
pub const fn succeeded(status: u32) -> bool {
    status & 0x8000_0000 == 0
}

/// LockForProcess に渡す 32 ビットの単精度の WAVEFORMATEXTENSIBLE。
#[must_use]
pub fn float_format(channels: Channels, rate: u32) -> Vec<u8> {
    let align = channels.count().saturating_mul(4);
    let mask = mask_of(channels).absent(Absent::NotFound, 0);
    let mut bytes = Vec::with_capacity(FORMAT_BYTES);
    bytes.extend(EXTENSIBLE.to_le_bytes());
    bytes.extend(channels.count().to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend(rate.saturating_mul(u32::from(align)).to_le_bytes());
    bytes.extend(align.to_le_bytes());
    bytes.extend(32u16.to_le_bytes());
    bytes.extend(22u16.to_le_bytes());
    bytes.extend(32u16.to_le_bytes());
    bytes.extend(mask.to_le_bytes());
    // KSDATAFORMAT_SUBTYPE_IEEE_FLOAT {00000003-0000-0010-8000-00AA00389B71}。
    bytes.extend([3, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71]);
    bytes
}

/// 標本 `samples` のメモリでの並び。
#[must_use]
pub fn bytes_of(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|sample| sample.to_le_bytes()).collect()
}

/// メモリの並び `bytes` の標本。
#[must_use]
pub fn samples_of(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|word| f32::from_le_bytes(*word)).collect()
}

/// `count` 個の単精度の数のバイトの数。
#[must_use]
pub fn bytes_for(count: usize) -> u32 {
    u32::clamped(count).saturating_mul(4)
}

/// チャンネルの数 `channels` の標本 `count` 個の、チャンネルごとの数。
#[must_use]
pub fn frames_in(count: usize, channels: Channels) -> u32 {
    u32::clamped(count).checked_div(u32::from(channels.count())).absent(Absent::PastEnd, 0)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Block, FORMAT_BYTES, bytes_for, bytes_of, descriptor_bytes, descriptors, float_format, frames_in, samples_of, succeeded};
    use crate::units::Channels;

    proptest! {
        #[test]
        fn samples_survive_their_bytes(samples in prop::collection::vec(-1.0f32..1.0, 0..64)) {
            let bytes = bytes_of(&samples);
            prop_assert_eq!(bytes.len(), usize::try_from(bytes_for(samples.len())).unwrap());
            prop_assert_eq!(samples_of(&bytes), samples);
        }

        #[test]
        fn formats_describe_their_channels(count in 1..=8u32, rate in 1_000..=200_000u32) {
            let Some(channels) = Channels::new(count) else { return Err(TestCaseError::fail("チャンネル")) };
            let format = float_format(channels, rate);
            prop_assert_eq!(format.len(), FORMAT_BYTES);
            prop_assert_eq!(&format[2..4], &u16::try_from(count).unwrap().to_le_bytes()[..]);
            prop_assert_eq!(&format[8..12], &rate.saturating_mul(count).saturating_mul(4).to_le_bytes()[..]);
        }

        #[test]
        fn descriptors_are_twelve_bytes(words in prop::collection::vec(any::<[u32; 3]>(), 0..8)) {
            let bytes: Vec<u8> = words.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
            prop_assert_eq!(bytes.len(), usize::try_from(descriptor_bytes(u32::try_from(words.len()).unwrap())).unwrap());
            prop_assert_eq!(descriptors(&bytes), words);
        }

        #[test]
        fn frames_and_offsets(count in 1..=8u32, frames in 0..2000u32, base: u32, offset in 0..100u32, status: u32) {
            let Some(channels) = Channels::new(count) else { return Err(TestCaseError::fail("チャンネル")) };
            let samples = usize::try_from(count.saturating_mul(frames)).unwrap();
            prop_assert_eq!(frames_in(samples, channels), frames);
            prop_assert_eq!(Block(base).at(offset), base.wrapping_add(offset));
            prop_assert_eq!(succeeded(status), status < 0x8000_0000);
        }
    }

    #[test]
    fn an_interleaved_block_is_four_bytes_a_sample() {
        proptest::proptest!(|(frames: u32, channels: u16)| {
            let product = u64::from(frames).saturating_mul(4).saturating_mul(u64::from(channels));
            let small = u64::from(frames) <= u64::from(u32::MAX / 4);
            proptest::prop_assert_eq!(super::Interleaved { frames, channels }.bytes().map(u64::from), (small && u32::try_from(product).is_ok()).then_some(product));
        });
    }

}
