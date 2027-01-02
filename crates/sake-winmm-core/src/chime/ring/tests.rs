//! 鳴っている音の終わりと止め方。

use kome::{InstanceId, Instant, ThreadId};
use proptest::prelude::*;
use sake_host::Sound;

use super::Chime;
use crate::effect::{Effect, Effects};
use crate::wave::clip::Clip;
use crate::wave::pcm::{Pcm, WaveFormat};

/// 4000 Hz の 16 ビット 1 チャンネルで `bytes` バイトの音。
fn clip(bytes: u32) -> Clip {
    let pcm = Pcm::new(WaveFormat { tag: 1, channels: 1, rate: 4000, avg: 8000, block: 2, bits: 16 }).expect("形式");
    Clip { pcm, rate: 8000, data: vec![7; sake_num::host_len(bytes)], len: bytes }
}

/// ミリ秒 `millis` の時刻。
fn at(millis: u64) -> Instant {
    Instant::from_nanos(millis.saturating_mul(1_000_000))
}

/// 知らせの中の、閉じた流れの数。
fn closed(effects: &Effects) -> usize {
    effects.0.iter().filter(|effect| matches!(effect, Effect::Sound(Sound::Close { .. }))).count()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_chime_ends_after_its_length(half_frames in 0_u32..2000, looping: bool, later in 0_u64..3000) {
        let owner = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let bytes = half_frames.saturating_mul(2);
        let length = u64::from(bytes).div_euclid(8);
        let mut started = Effects::default();
        let chime = Chime::begin(owner, clip(bytes), looping, None, at(0), &mut started);
        let mut effects = Effects::default();
        match chime.advance(at(later), &mut effects) {
            Some((chime, next)) => {
                prop_assert!(looping || later <= length);
                prop_assert!(next >= at(later));
                let mut stopped = Effects::default();
                chime.stop(at(later), &mut stopped);
                prop_assert!(closed(&stopped) <= 1);
            }
            None => prop_assert!(bytes == 0 || (!looping && later >= length)),
        }
    }
}
