//! 出力の終端の音量 (IAudioEndpointVolume) の状態と計算 (Windows 実機 guest/wasapivolume.golden)。
//!
//! 音量はチャンネルごとのデシベルで持つ。段の値 (0 から 1) とデシベルは `10^(dB/35)` の曲線で行き来する。
//! 値は f32 のビットで持ち、計算は f64 で行って f32 に丸める (実機の値とビットまで一致する)。

use sake_num::{Absent, OrAbsent as _, narrow};
use sake_save::Save;

/// 下限のデシベル。
pub const LOWEST: f32 = -96.0;
/// 段のデシベル (GetVolumeRange の刻み)。
pub const INCREMENT: f32 = 1.5;
/// 出力の終端のチャンネルの数。
pub const CHANNELS: u16 = 2;
/// 段の数 (GetVolumeStepInfo)。
pub const STEPS: u16 = 51;
/// 左右の差がこれ以下なら同じ大きさとみなすデシベル (ずらしの丸めで出る差は 1e-4 より小さい)。
const SAME: f32 = 0.001;
/// 曲線の、デシベルを割る数。
const CURVE: f64 = 35.0;

/// 曲線の下端の値。
fn floor() -> f64 {
    libm::pow(10.0, f64::from(LOWEST) / CURVE)
}

/// デシベル `decibels` の段の値。
///
/// # 契約
/// - 後: 下限は 0、0 dB は 1、単調 @test(the_curve_matches_windows)
#[must_use]
pub fn scalar_of(decibels: f32) -> f32 {
    let floor = floor();
    narrow((libm::pow(10.0, f64::from(decibels) / CURVE) - floor) / (1.0 - floor))
}

/// 段の値 `scalar` のデシベル。
///
/// # 契約
/// - 後: 0 は下限、1 は 0 dB、単調 @test(the_curve_matches_windows)
#[must_use]
pub fn decibels_of(scalar: f32) -> f32 {
    let floor = floor();
    narrow(CURVE * libm::log10(f64::from(scalar) * (1.0 - floor) + floor))
}

/// 段の値と、デシベルの音量が受ける範囲。範囲の外は E_INVALIDARG、数でない値は受けて 0 dB にする。
///
/// # 契約
/// - 後: 数でないか、`low` 以上 `high` 以下なら真 @test(levels_outside_the_range_are_refused)
#[must_use]
pub fn taken(value: f32, low: f32, high: f32) -> bool {
    value.is_nan() || (low..=high).contains(&value)
}

/// 出力の終端の音量と消音。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Volume {
    /// チャンネルごとのデシベルのビット (0 dB で始まる)。
    decibels: [u32; 2],
    /// SetMute に渡した値 (0 でなければ消音)。
    muted: u32,
    /// 全体の値を持つチャンネルが右か。大きい方で、差が [`SAME`] 以内になっても前のまま。
    right_leads: bool,
}

impl Volume {
    /// チャンネル `channel` のデシベル。
    ///
    /// # 契約
    /// - 後: チャンネルは 0 か 1、他は `None` @test(the_master_keeps_the_balance)
    #[must_use]
    pub fn channel(self, channel: u32) -> Option<f32> {
        usize::try_from(channel).ok().and_then(|channel| self.decibels.get(channel)).map(|bits| f32::from_bits(*bits))
    }

    /// 左右の差が開いていれば、大きい方を全体の値を持つチャンネルにする。
    fn lead(&mut self) {
        let [left, right] = self.decibels.map(f32::from_bits);
        if right > left + SAME {
            self.right_leads = true;
        } else if left > right + SAME {
            self.right_leads = false;
        }
    }

    /// 全体のデシベル (全体の値を持つチャンネルの値。数でなければ他の値)。
    ///
    /// # 契約
    /// - 後: 大きい方。差が [`SAME`] 以内なら、前に大きかった方 @test(the_master_keeps_the_balance) @test(equal_channels_keep_the_leader)
    #[must_use]
    pub fn master(self) -> f32 {
        let [left, right] = self.decibels.map(f32::from_bits);
        let (first, second) = if self.right_leads { (right, left) } else { (left, right) };
        if first.is_nan() { second } else { first }
    }

    /// 全体を `decibels` にする。全体の値を持つチャンネルはその値に、他は差を保ってずらし、下限で止める。
    ///
    /// # 契約
    /// - 前: `decibels` は下限以上 0 以下か、数でない値 (0 dB にする)
    /// - 後: 全体は `decibels` @test(the_master_keeps_the_balance)
    pub fn set_master(&mut self, decibels: f32) {
        let decibels = settled(decibels);
        let (old, leader) = (self.master(), usize::from(self.right_leads));
        for (channel, bits) in self.decibels.iter_mut().enumerate() {
            let value = f32::from_bits(*bits);
            let moved = if channel == leader { decibels } else { settled(value + (decibels - old)).clamp(LOWEST, 0.0) };
            *bits = moved.to_bits();
        }
    }

    /// チャンネル `channel` を `decibels` にする。チャンネルが無ければ偽。
    ///
    /// # 契約
    /// - 後: 他のチャンネルは変わらない @test(the_master_keeps_the_balance)
    pub fn set_channel(&mut self, channel: u32, decibels: f32) -> bool {
        let Some(bits) = usize::try_from(channel).ok().and_then(|channel| self.decibels.get_mut(channel)) else { return false };
        *bits = decibels.to_bits();
        self.lead();
        true
    }

    /// SetMute に渡した値。
    ///
    /// # 契約
    /// - 後: 覚えた値そのまま @test(muting_twice_says_nothing_changed)
    #[must_use]
    pub const fn muted(self) -> u32 {
        self.muted
    }

    /// 消音を `muted` にする。値が変わったら真。
    ///
    /// # 契約
    /// - 後: 前と同じ値なら偽 @test(muting_twice_says_nothing_changed)
    pub const fn set_muted(&mut self, muted: u32) -> bool {
        core::mem::replace(&mut self.muted, muted) != muted
    }

    /// チャンネルごとの、音の振幅に掛ける倍率。消音は 0。
    ///
    /// # 契約
    /// - 後: 0 dB は 1、消音は 0 @test(the_amplitude_follows_the_decibels)
    #[must_use]
    pub fn gains(self) -> [f32; 2] {
        self.decibels.map(|bits| if self.muted != 0 { 0.0 } else { narrow(libm::pow(10.0, f64::from(f32::from_bits(bits)) / 20.0)) })
    }
}

/// 数でない値は 0 dB。
const fn settled(decibels: f32) -> f32 {
    if decibels.is_nan() { 0.0 } else { decibels }
}

/// 受けた段の値のデシベル。数でない値は 0 dB。
///
/// # 契約
/// - 後: 数でなければ 0、他は [`decibels_of`] @test(levels_outside_the_range_are_refused)
#[must_use]
pub fn decibels_of_taken(scalar: f32) -> f32 {
    if scalar.is_nan() { 0.0 } else { decibels_of(scalar) }
}

/// デシベル `decibels` に一番近い段。
///
/// # 契約
/// - 後: 段は段の数より小さい @test(steps_are_the_nearest_fiftieths)
#[must_use]
pub fn step_of(decibels: f32) -> u16 {
    let last = STEPS.saturating_sub(1);
    let scaled = scalar_of(decibels) * f32::from(last);
    (0..last).find(|step| scaled < f32::from(*step) + 0.5).absent(Absent::NotFound, last)
}

/// 段 `step` のデシベル (段の数を超えれば一番上)。
///
/// # 契約
/// - 後: 段の値 `step / (段の数 - 1)` のデシベル @test(steps_are_the_nearest_fiftieths)
#[must_use]
pub fn decibels_of_step(step: u16) -> f32 {
    let last = STEPS.saturating_sub(1);
    decibels_of(f32::from(step.min(last)) / f32::from(last))
}

#[cfg(test)]
mod tests;
