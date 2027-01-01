//! 装置の再生・停止・移動。

use kome::{InstanceId, Instant, ThreadId};
use proptest::prelude::*;
use sake_host::Sound;
use sake_winapi::args::Hwnd;

use super::{Playing, sound, stream};
use crate::effect::{Effect, Effects};
use crate::mci::Notice;
use crate::unit::Unit;
use crate::wave::clip::Clip;
use crate::wave::deck::{Deck, Media};
use crate::wave::pcm::{Pcm, WaveFormat};
use crate::wave::play::Travel;
use crate::words::{Goal, Reach};

/// 4000 Hz の 16 ビット 1 チャンネルで 2000 バイト (250 ミリ秒) の装置。
fn deck() -> Deck {
    let pcm = Pcm::new(WaveFormat { tag: 1, channels: 1, rate: 4000, avg: 8000, block: 2, bits: 16 }).expect("形式");
    let clip = Clip { pcm, rate: 8000, data: vec![7; 2000], len: 2000 };
    let owner = ThreadId::saved(1, core::num::NonZeroU32::MIN, InstanceId::new(1));
    Deck::new(owner, String::from("se"), Some(Media { full: String::from("C:\\se.wav"), clip }))
}

/// ミリ秒 `millis` の時刻。
fn at(millis: u64) -> Instant {
    Instant::from_nanos(millis.saturating_mul(1_000_000))
}

/// 並びの中の、ウィンドウへの知らせの理由。
fn notices(effects: &Effects) -> Vec<Notice> {
    effects.0.iter().filter_map(|effect| if let Effect::Notify { notice, .. } = effect { Some(*notice) } else { None }).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn prop_a_played_deck_is_closed_and_tells_once(id in 1_u32..20, later in 250_u64..2000) {
        let mut deck = deck();
        let mut playing = Playing { id, deck: &mut deck };
        let mut started = Effects::default();
        let window = Hwnd(5);
        prop_assert_eq!(playing.play(Reach { from: None, to: None }, Some(window), at(0), &mut started), Ok(()));
        let pcm = playing.deck.media.as_ref().map(|media| media.clip.pcm);
        let opened = pcm.map(|pcm| Effect::Sound(Sound::Open { stream: stream(id), format: sound(pcm) }));
        prop_assert_eq!(started.0.first(), opened.as_ref());
        prop_assert_eq!(started.0.last(), Some(&Effect::Wake));
        let mut ended = Effects::default();
        prop_assert_eq!(playing.advance(at(later), &mut ended), None);
        let closed = Effect::Sound(Sound::Close { stream: stream(id) });
        prop_assert!(ended.0.contains(&closed));
        prop_assert_eq!(notices(&ended), vec![Notice::Finished]);
        let mut again = Effects::default();
        playing.close(at(later), &mut again);
        playing.silence(&mut again);
        prop_assert_eq!(again, Effects::default());
    }

    #[test]
    fn prop_positions_stay_in_the_file(moment in 0_u64..600, target in 0_u32..250, once: bool) {
        let mut deck = deck();
        deck.once = once;
        let mut playing = Playing { id: 1, deck: &mut deck };
        let mut effects = Effects::default();
        let window = Hwnd(9);
        prop_assert!(playing.pause(at(0), &mut effects).is_err());
        prop_assert!(playing.resume(at(0), &mut effects).is_err());
        prop_assert_eq!(playing.play(Reach { from: None, to: None }, Some(window), at(0), &mut effects), Ok(()));
        let mut paused = Effects::default();
        let pause = playing.pause(at(moment), &mut paused);
        prop_assert!(playing.position(at(moment)) <= 2000);
        if pause.is_ok() {
            let held = playing.position(at(moment));
            prop_assert_eq!(playing.position(at(moment.saturating_add(100))), held);
            prop_assert_eq!(playing.resume(at(moment), &mut paused), Ok(()));
            prop_assert_eq!(paused.0.last(), Some(&Effect::Wake));
        }
        let mut sought = Effects::default();
        prop_assert_eq!(playing.seek(Goal::At(target), at(moment), &mut sought), Ok(()));
        prop_assert_eq!(playing.deck.unit, Unit::Millis);
        prop_assert_eq!(playing.position(at(moment)), target.saturating_mul(8));
        prop_assert_eq!(playing.finished_once(), once);
        let mut stopped = Effects::default();
        playing.stop(Some(window), at(moment), &mut stopped);
        prop_assert_eq!(notices(&stopped), vec![Notice::Finished]);
        prop_assert_eq!(stopped.0.contains(&Effect::Wake), once);
        let travel = playing.deck.travel;
        prop_assert_eq!(travel, Travel::Stopped { at: target.saturating_mul(8) });
    }
}
