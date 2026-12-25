//! 一回の拍の長さと、混ぜる周波数の決まり。

use sake_save::Save;

use crate::units::{Frames, Rate};

/// 一回の拍の長さ (XAudio2Create の旗で決まる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Quantum {
    /// 10 ミリ秒。
    #[save(1)]
    Hundredth,
    /// 48000 Hz で 1024 標本 (XAUDIO2_1024_QUANTUM)。
    #[save(2)]
    Thousand24,
}

/// 初めの拍から数えた拍の番号。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct PassNumber(pub u64);

/// 初めの拍からのナノ秒。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Elapsed(pub u64);

impl Quantum {
    /// 混ぜる声の周波数を、一回の拍が整数の標本になる周波数にする。
    ///
    /// # 契約
    /// - 後: 100 (1024 標本の拍なら 375) の倍数はそのまま。他は切り捨て、32000 より小さくなれば一つ上の倍数 @kani(xaudio2_rates_are_whole_passes)
    #[must_use]
    pub const fn rate(self, rate: Rate) -> Rate {
        let rate = rate.hertz();
        let (count, unit) = match self {
            Quantum::Hundredth => (rate / 100, 100u32),
            Quantum::Thousand24 => (rate / 375, 375),
        };
        let lower = count.saturating_mul(unit);
        Rate::clamped(if lower != rate && lower < 32_000 { lower.saturating_add(unit) } else { lower })
    }

    /// 周波数 `rate` で一回の拍に出す標本の数。
    ///
    /// # 契約
    /// - 後: [`Quantum::rate`] の答えなら、拍の長さちょうどの整数 @kani(xaudio2_rates_are_whole_passes)
    #[must_use]
    pub const fn frames(self, rate: Rate) -> Frames {
        Frames(match self {
            Quantum::Hundredth => rate.hertz() / 100,
            Quantum::Thousand24 => rate.hertz().saturating_mul(8) / 375,
        })
    }

    /// 拍 `pass` の始まる時。
    ///
    /// # 契約
    /// - 後: 拍の長さの倍数 (1024 標本の拍は 64/3 ミリ秒の倍数を切り捨て)
    #[must_use]
    pub const fn starts(self, pass: PassNumber) -> Elapsed {
        Elapsed(match self {
            Quantum::Hundredth => pass.0.saturating_mul(10_000_000),
            Quantum::Thousand24 => pass.0.saturating_mul(64_000_000) / 3,
        })
    }

    /// `elapsed` までに始まった最後の拍。
    ///
    /// # 契約
    /// - 後: [`Quantum::starts`] が `elapsed` 以下の、最大の番号 @kani(xaudio2_passes_are_counted) @kani(xaudio2_long_passes_are_counted)
    #[must_use]
    pub const fn reached(self, elapsed: Elapsed) -> PassNumber {
        PassNumber(match self {
            Quantum::Hundredth => elapsed.0 / 10_000_000,
            Quantum::Thousand24 => elapsed.0.saturating_mul(3).saturating_add(2) / 64_000_000,
        })
    }
}

#[cfg(test)]
mod tests;
