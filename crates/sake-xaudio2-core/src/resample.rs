//! 周波数の変換の後の標本。xaudio2_9.dll は前後の二つを直線で補う (単精度の `a + (b - a) t`)。どの二つと重みかは
//! [`crate::pace`] の道のりで決まり、バッファの区切りに関係なく、使う標本は一続きに読む (guest/xaudiosrc.golden と
//! guest/xaudiorate.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::pace::Place;

/// 直前の拍で使った最後の二標本 (古い順。声のチャンネルの順)。空なら無音。
#[derive(Clone, Debug, Default, PartialEq, Save)]
pub struct History {
    /// 二標本分の値。
    #[save(1)]
    samples: Vec<f32>,
}

/// 拍で使う標本。
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    /// チャンネルの順に並ぶ値。
    pub samples: &'a [f32],
    /// チャンネルの数。
    pub channels: usize,
}

impl History {
    /// 無音 (声の初め)。
    pub(crate) const EMPTY: History = History { samples: Vec::new() };

    /// 使った標本 `input` の後の二標本を持つ。
    pub fn keep(&mut self, input: Input<'_>) {
        let whole = input.channels.saturating_mul(2);
        let mut samples = std::mem::take(&mut self.samples);
        samples.resize(whole, 0.0);
        samples.extend_from_slice(input.samples);
        self.samples = samples.split_off(samples.len().saturating_sub(whole));
    }

    /// 番号 `frame` の標本の、チャンネル `channel` の値。負は持っている標本、`input` より後は無音。
    fn at(&self, input: Input<'_>, frame: i32, channel: usize) -> f32 {
        let place = |frame: usize| frame.saturating_mul(input.channels).saturating_add(channel);
        let value = match usize::try_from(frame) {
            Ok(frame) => input.samples.get(place(frame)),
            Err(_) => usize::try_from(frame.saturating_add(2)).ok().and_then(|frame| self.samples.get(place(frame))),
        };
        value.copied().absent(Absent::PastEnd, 0.0)
    }

    /// `places` の位置の標本。
    ///
    /// # 契約
    /// - 後: 位置の数とチャンネルの数の積だけ並ぶ @test(converted_samples_lie_between_their_neighbours)
    #[must_use]
    pub fn read(&self, input: Input<'_>, places: &[Place]) -> Vec<f32> {
        let mut out = Vec::new();
        for place in places {
            for channel in 0..input.channels {
                let before = self.at(input, place.index.saturating_sub(1), channel);
                let after = self.at(input, place.index, channel);
                out.push(before + (after - before) * place.part);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
