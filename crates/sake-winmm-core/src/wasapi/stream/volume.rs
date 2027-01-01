//! 流れの音量: セッションの音量と消音 (ISimpleAudioVolume) と、チャンネルごとの音量 (IAudioStreamVolume)。値は浮動小数点のビットで持つ
//! (Windows 実機 guest/wasapiservice.golden)。

use sake_save::Save;

use crate::wasapi::format::narrowed;

/// 1.0 のビット。
pub const FULL: u32 = 0x3f80_0000;

/// 受ける音量か。
///
/// # 契約
/// - 後: 0 以上 1 以下なら真 (-0.0 は真、NaN は偽) @test(only_levels_between_zero_and_one_are_taken)
#[must_use]
pub fn accepted(bits: u32) -> bool {
    (0.0..=1.0).contains(&f32::from_bits(bits))
}

/// セッションの音量と消音。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Master {
    /// 音量のビット。
    pub level: u32,
    /// SetMute に渡した値 (0 でなければ消音)。
    pub muted: u32,
}

impl Default for Master {
    fn default() -> Master {
        Master { level: FULL, muted: 0 }
    }
}

impl Master {
    /// チャンネルの音量 `channel` と合わせた倍率。
    ///
    /// # 契約
    /// - 後: 消音なら 0、他は二つの積 @test(the_gain_scales_each_channel)
    #[must_use]
    pub fn factor(self, channel: u32) -> f32 {
        if self.muted != 0 { 0.0 } else { f32::from_bits(self.level) * f32::from_bits(channel) }
    }
}

/// 16 ビットのフレームの列 `bytes` に、チャンネルごとの音量 `channels` と `master` を掛ける。
///
/// # 契約
/// - 後: 各サンプルは自分のチャンネルの倍率を掛けた値に最も近い整数 @test(the_gain_scales_each_channel)
pub fn apply(bytes: &mut [u8], master: Master, channels: &[u32]) {
    for (sample, channel) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(channels.iter().cycle()) {
        // -1 から 1 の値にして、浮動小数点のサンプルと同じ丸めで 16 ビットに戻す。
        let scaled = narrowed((f32::from(i16::from_le_bytes(*sample)) * master.factor(*channel) / 32768.0).to_bits());
        *sample = scaled.to_le_bytes();
    }
}

#[cfg(test)]
mod tests;
