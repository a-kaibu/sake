//! 声の試験で使う、決まった声。

use crate::format::{Verdict, Wave};
use crate::units::{Channels, Rate, Ratio};
use crate::voice::{Kind, Source, Voice};

/// 2 チャンネル 48 kHz の 16 ビット PCM を鳴らす、作った旗 `flags` のソース声。
pub(crate) fn pcm_source(flags: u32) -> Voice {
    let (stereo, rate) = (Channels::new(2).expect("2"), Rate::new(48_000).expect("rate"));
    let wave = Wave { tag: 1, channels: 2, rate: 48_000, average: 192_000, align: 4, bits: 16, extra: 0, wide: None, adpcm: None };
    let Verdict::Accepted(format) = wave.verdict() else { panic!("16 ビットの PCM") };
    Voice::new(flags, stereo, rate, Vec::new(), Kind::Source(Box::new(Source::new(format, Ratio::ONE, None))))
}
