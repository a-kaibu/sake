//! XAudio2 の値の型。Windows の受ける範囲の外の値は作れない。

use sake_save::Save;

/// 周波数 (XAUDIO2_MIN_SAMPLE_RATE から XAUDIO2_MAX_SAMPLE_RATE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent, valid = |rate: &Rate| Rate::new(rate.0).is_some())]
pub struct Rate(u32);

impl Rate {
    /// 48000 Hz (仮想の終端の周波数)。
    pub const DEFAULT: Rate = Rate(48_000);

    /// 一秒に `hertz` 標本の周波数。
    ///
    /// # 契約
    /// - 拒む: 1000 から 200000 の外なら `None`
    #[must_use]
    pub const fn new(hertz: u32) -> Option<Rate> {
        if hertz >= 1_000 && hertz <= 200_000 { Some(Rate(hertz)) } else { None }
    }

    /// 範囲の外なら近い方の端に収めた周波数。
    pub(crate) const fn clamped(hertz: u32) -> Rate {
        Rate(if hertz < 1_000 { 1_000 } else if hertz > 200_000 { 200_000 } else { hertz })
    }

    /// 一秒の標本の数。
    #[must_use]
    pub const fn hertz(self) -> u32 {
        self.0
    }
}

/// チャンネルの数 (1 から XAUDIO2_MAX_AUDIO_CHANNELS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent, valid = |channels: &Channels| Channels::new(u32::from(channels.0)).is_some())]
pub struct Channels(u16);

impl Channels {
    /// 左右の 2 チャンネル (仮想の終端のチャンネルの数)。
    pub const STEREO: Channels = Channels(2);

    /// `count` チャンネル。
    ///
    /// # 契約
    /// - 拒む: 1 から 64 の外なら `None`
    #[must_use]
    pub fn new(count: u32) -> Option<Channels> {
        u16::try_from(count).ok().filter(|count| (1..=64).contains(count)).map(Channels)
    }

    /// チャンネルの数。
    #[must_use]
    pub const fn count(self) -> u16 {
        self.0
    }
}

/// 標本の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Frames(pub u32);

/// アプリがバッファに付けた値 (pContext)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Context(pub u32);

/// ゲストのメモリの中の、バッファの標本の番地。ここでは覚えるだけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct SampleData(pub u32);

/// 周波数の比 (XAUDIO2_MIN_FREQ_RATIO から XAUDIO2_MAX_FREQ_RATIO)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(transparent, valid = |ratio: &Ratio| Ratio::new(ratio.0).is_some())]
pub struct Ratio(f32);

impl Ratio {
    /// 下限 (1/1024)。
    pub const LEAST: Ratio = Ratio(1.0 / 1024.0);
    /// 変えない比。
    pub const ONE: Ratio = Ratio(1.0);
    /// 上限。
    pub const MOST: Ratio = Ratio(1024.0);

    /// 声を作る時に頼む、比の上限。
    ///
    /// # 契約
    /// - 拒む: 1/1024 から 1024 の外と、数でない値なら `None`
    #[must_use]
    pub fn new(ratio: f32) -> Option<Ratio> {
        (Ratio::LEAST.0..=Ratio::MOST.0).contains(&ratio).then_some(Ratio(ratio))
    }

    /// 頼まれた比を、下限から `most` までに収める (SetFrequencyRatio)。
    ///
    /// # 契約
    /// - 後: 数でない値は `most` @kani(xaudio2_ratios_are_bounded)
    #[must_use]
    pub const fn clamped(ratio: f32, most: Ratio) -> Ratio {
        Ratio(ratio.min(most.0).max(Ratio::LEAST.0))
    }

    /// 比の値。
    #[must_use]
    pub const fn value(self) -> f32 {
        self.0
    }
}
