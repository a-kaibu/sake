//! 再生の動きの Kani の証明。

use super::{Completion, FilterState, Motion, Playback};
use kome::{Duration, Instant};

/// どの状態からのどの操作でも、音楽の時刻は 0 から終わりの間に留まり、終わりの知らせは着いた後の一度だけ。
#[kani::proof]
#[kani::unwind(1)]
fn midi_playback_steps() {
    let (length, from, anchor, now): (u64, u64, u64, u64) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(from <= length && anchor <= now);
    let from = Duration::from_nanos(from);
    let told: bool = kani::any();
    let motion = match kani::any::<u8>() {
        0 => Motion::Stopped { from },
        1 => Motion::Paused { from },
        _ => Motion::Running { anchor: Instant::from_nanos(anchor), from, told },
    };
    let mut song = Playback { length: Duration::from_nanos(length), motion };
    let (now, before) = (Instant::from_nanos(now), song);
    let at = before.position(now);
    assert!(from <= at && at <= before.length);
    let running = before.state() == FilterState::Running;
    match kani::any::<u8>() {
        0 => {
            let (state, started) = song.run(now);
            assert_eq!((state, started), (before.state(), if running { None } else { Some(from) }));
            assert_eq!(song.state(), FilterState::Running);
            assert_eq!(song.position(now), at);
            assert!(!running || song == before);
        }
        1 => {
            assert_eq!(song.pause(now), before.left(now));
            assert_eq!((song.state(), song.position(now)), (FilterState::Paused, at));
        }
        2 => {
            assert_eq!(song.stop(now), before.left(now));
            assert_eq!(song.state(), FilterState::Stopped);
            assert_eq!(song.position(now), if at == before.length { at } else { Duration::from_nanos(0) });
        }
        _ => {
            let open = running && !told;
            match song.completion(now) {
                Completion::Wrong => assert!(!open && song == before),
                Completion::Reached => {
                    assert!(open && at == before.length);
                    assert_eq!(song.completion(now), Completion::Wrong);
                }
                // 時計の終わりを越える終わりの時刻は、時計の終わりになる。
                Completion::Due(due) => assert!(open && at < before.length && (now < due || due.nanos() == u64::MAX) && song == before),
            }
        }
    }
}
