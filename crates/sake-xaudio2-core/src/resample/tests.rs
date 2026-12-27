//! 周波数の変換の標本の性質。Windows との一致は guest/xaudiosrc.golden と guest/xaudiorate.golden が確かめる。

use proptest::prelude::*;

use super::{History, Input};
use crate::pace::{Pace, Position, Walk};
use crate::quantum::Quantum;
use crate::units::{Rate, Ratio};

proptest! {
    #[test]
    fn places_cover_the_pass(rate in 1_000..=200_000u32, ratio in 0.001f32..8.0, mono in any::<bool>()) {
        let walk = if mono { Walk::Mono16 } else { Walk::Stereo16 };
        let out = Quantum::Hundredth.rate(Rate::DEFAULT);
        let frames = Quantum::Hundredth.frames(out);
        let pace = Pace::new(Rate::new(rate).unwrap(), Ratio::new(ratio).unwrap(), out, frames, walk);
        let mut position = Position::START;
        for _ in 0..4 {
            let need = pace.need(position);
            if let Some(places) = pace.places(position) {
                prop_assert_eq!(places.len(), usize::try_from(frames.0).unwrap());
                let last = i32::try_from(need.0).unwrap();
                prop_assert!(places.iter().all(|place| place.index >= -1 && place.index <= last && (0.0..=1.0).contains(&place.part)));
            }
            position = pace.after(position, need);
        }
    }

    #[test]
    fn converted_samples_lie_between_their_neighbours(samples in prop::collection::vec(-1.0f32..1.0, 2..64), rate in 1_000..=96_000u32) {
        let out = Quantum::Hundredth.rate(Rate::DEFAULT);
        let pace = Pace::new(Rate::new(rate).unwrap(), Ratio::ONE, out, Quantum::Hundredth.frames(out), Walk::Single);
        let history = History::default();
        let input = Input { samples: &samples, channels: 1 };
        let places = pace.places(Position::START);
        let Some(places) = places else { return Ok(()) };
        let heard = history.read(input, &places);
        prop_assert!(heard.iter().all(|value| (-1.0001..=1.0001).contains(value)));
        let mut kept = History::default();
        kept.keep(input);
        prop_assert_eq!(kept.samples.len(), 2);
        prop_assert_eq!(kept.samples.last(), samples.last());
    }
}
