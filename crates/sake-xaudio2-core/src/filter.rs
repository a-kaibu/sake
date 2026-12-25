//! 声と送りのフィルタ。
//!
//! 状態はチャンネルごとの低域と帯域の二つで、全ての種類が同じ状態を使う。Windows 実機の標本とビットまで一致する
//! (guest/xaudiofmix.golden): 状態可変フィルタは `h = x - l - q b`、`b = f h + b`、`l = f b + l` の順で、低域は `l`、帯域は
//! `b`、高域は `h`、帯域除去は `h + l`。一次の低域は `l = f x + (1 - f) l`、一次の高域は `x - l`。種類や値を替えても状態は残る。

use sake_save::Save;

use crate::voice::Filter;

/// 一つのチャンネルの状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Save)]
pub struct Memory {
    /// 低域の出力。
    #[save(1)]
    low: f32,
    /// 帯域の出力。
    #[save(2)]
    band: f32,
}

/// 種類 (XAUDIO2_FILTER_TYPE)。
const LOW: u32 = 0;
/// 帯域。
const BAND: u32 = 1;
/// 高域。
const HIGH: u32 = 2;
/// 帯域除去。
const NOTCH: u32 = 3;
/// 一次の低域。
const ONE_POLE_LOW: u32 = 4;

impl Filter {
    /// 一つの標本を通し、状態を進める。
    fn step(self, memory: &mut Memory, sample: f32) -> f32 {
        let [kind, frequency, damping] = self.words();
        let (frequency, damping) = (f32::from_bits(frequency), f32::from_bits(damping));
        if kind >= ONE_POLE_LOW {
            memory.low = frequency * sample + (1.0 - frequency) * memory.low;
            return if kind == ONE_POLE_LOW { memory.low } else { sample - memory.low };
        }
        let high = sample - memory.low - damping * memory.band;
        memory.band += frequency * high;
        memory.low += frequency * memory.band;
        match kind {
            LOW => memory.low,
            BAND => memory.band,
            HIGH => high,
            NOTCH => high + memory.low,
            _ => sample,
        }
    }

    /// チャンネルの順に並んだ標本 `samples` を通し、`memory` を進める。`memory` はチャンネルの数にする。
    pub(crate) fn run(self, memory: &mut Vec<Memory>, channels: usize, samples: &mut [f32]) {
        memory.resize(channels, Memory::default());
        for frame in samples.chunks_exact_mut(channels.max(1)) {
            for (sample, memory) in frame.iter_mut().zip(memory.iter_mut()) {
                *sample = self.step(memory, *sample);
            }
        }
    }
}

#[cfg(test)]
mod tests;
