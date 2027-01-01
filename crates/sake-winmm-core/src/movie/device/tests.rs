//! 動画の装置の再生・停止・進め方。

use kome::Instant;
use proptest::prelude::*;
use sake_host::HostPath;
use sake_winapi::args::Hwnd;

use super::{Device, Stage};
use crate::effect::{Effect, Effects};
use crate::mci::Notice;
use crate::movie::Movie;
use crate::movie::motion::{Motion, Replay};

const CLIP: &[u8] = include_bytes!("../../../../../guest/mpegdec/clip.mpg");

/// 映すウィンドウのある装置。
fn device(id: u32) -> Device {
    let mut device = Device::new(id, HostPath::new(Vec::new()).folded(), Movie::open(CLIP).expect("動画"));
    device.stage = Some(Stage { target: Hwnd(2), screen: Hwnd(3) });
    device
}

/// ミリ秒 `millis` の時刻。
fn at(millis: u64) -> Instant {
    Instant::from_nanos(millis.saturating_mul(1_000_000))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn prop_a_played_movie_ends_and_tells_once(id in 1_u32..20, audible: bool, later in 60_000_u64..90_000) {
        let mut device = device(id);
        let mut effects = Effects::default();
        device.replay(Replay { from: false, notify: true }, Hwnd(7), &mut effects);
        prop_assert_eq!(device.proceed(at(0), audible, &mut effects), device.stage);
        prop_assert_eq!(effects.0.last(), Some(&Effect::Wake));
        prop_assert_eq!(device.sounding, audible && device.movie.sound().is_some());
        let mut ended = Effects::default();
        prop_assert_eq!(device.advance(at(later), &mut ended), Ok(None));
        prop_assert_eq!(ended.notices(), vec![Notice::Finished]);
        prop_assert!(!device.sounding);
        let mut closed = Effects::default();
        device.silence(&mut closed);
        prop_assert_eq!(&closed, &Effects::default());
        let mut without = Device::new(id, device.path.clone(), device.start.clone());
        prop_assert_eq!(without.proceed(at(0), audible, &mut closed), None);
    }

    #[test]
    fn prop_stopping_and_pausing_keep_the_position(moment in 1_u64..100, from: bool) {
        let mut device = device(1);
        let mut effects = Effects::default();
        device.replay(Replay { from: false, notify: true }, Hwnd(7), &mut effects);
        prop_assert!(device.proceed(at(0), false, &mut effects).is_some());
        device.pause(at(moment), &mut effects);
        let held = device.motion.position(at(moment));
        prop_assert_eq!(device.motion.position(at(moment.saturating_add(5))), held);
        let mut again = Effects::default();
        device.replay(Replay { from, notify: true }, Hwnd(8), &mut again);
        prop_assert_eq!(again.notices(), vec![if from { Notice::Aborted } else { Notice::Superseded }]);
        let mut told = Effects::default();
        device.answer_at_once(Hwnd(9), &mut told);
        prop_assert_eq!(told.notices(), vec![Notice::Superseded, Notice::Finished]);
        prop_assert!(device.proceed(at(moment), false, &mut told).is_some());
        let mut stopped = Effects::default();
        prop_assert!(device.stop(Some(Hwnd(9)), at(moment), &mut stopped));
        prop_assert_eq!(stopped.notices(), vec![Notice::Finished]);
        let resting = matches!(device.motion, Motion::Stopped { .. });
        prop_assert!(resting);
        let mut idle = Effects::default();
        device.release_notice(Notice::Aborted, &mut idle);
        prop_assert_eq!(idle, Effects::default());
    }
}
