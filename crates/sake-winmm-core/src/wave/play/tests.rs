use kome::Instant;
use proptest::prelude::*;

use super::{Clip, Code, Goal, Player, Reach, Segment, Step, Travel, Unit, goal, range};
use crate::wave::pcm::{Pcm, WaveFormat};

/// 中身が位置ごとに違う、8000 バイト毎秒で一フレーム 2 バイトの 2000 バイト。
fn clip() -> Clip {
    let pcm = Pcm::new(WaveFormat { tag: 1, channels: 1, rate: 4000, avg: 8000, block: 2, bits: 16 }).unwrap();
    let data = (0..2000_u32).map(|at| u8::try_from(at % 251).unwrap()).collect();
    Clip { pcm, rate: 8000, data, len: 2000 }
}

/// ゲストの命令。
#[derive(Clone, Copy, Debug)]
enum Call {
    Play(Option<u32>, Option<u32>),
    Pause,
    Resume,
    Stop,
    Seek(Goal),
    Wait,
}

fn call() -> impl Strategy<Value = Call> {
    let value = proptest::option::of(0..300_u32);
    prop_oneof![
        (value.clone(), value).prop_map(|(from, to)| Call::Play(from, to)),
        Just(Call::Pause),
        Just(Call::Resume),
        Just(Call::Stop),
        prop_oneof![Just(Goal::Start), Just(Goal::End), (0..300_u32).prop_map(Goal::At)].prop_map(Call::Seek),
        Just(Call::Wait),
    ]
}

/// 装置と、聞こえた音の続きが始まるはずの位置。
struct World {
    clip: Clip,
    player: Player,
    expected: u32,
    now: u64,
}

impl World {
    /// 今まで進めて、聞こえた音が続きの位置の中身かを確かめる。
    fn advance(&mut self) -> Result<(), TestCaseError> {
        let Some(Step { bytes, next }) = self.player.advance(&self.clip, Instant::from_nanos(self.now)) else { return Ok(()) };
        let from = usize::try_from(self.expected).unwrap();
        prop_assert_eq!(bytes.as_slice(), self.clip.data.get(from..from.saturating_add(bytes.len())).unwrap());
        self.expected = self.expected.saturating_add(u32::try_from(bytes.len()).unwrap());
        prop_assert_eq!(self.expected, self.player.heard);
        prop_assert_eq!(next.is_none(), self.player.travel == Travel::Stopped { at: self.player.end });
        Ok(())
    }

    fn run(&mut self, call: Call) -> Result<(), TestCaseError> {
        self.advance()?;
        let now = Instant::from_nanos(self.now);
        let at = self.player.position(self.clip.pcm, now);
        match call {
            Call::Play(from, to) => {
                if let Ok(segment) = range(Unit::Millis, &self.clip, at, Reach { from, to }) {
                    self.player.start(segment, now);
                    self.expected = segment.from;
                }
            }
            Call::Pause => {
                let playing = self.player.travel != Travel::Stopped { at };
                prop_assert_eq!(self.player.pause(at).is_ok(), playing);
            }
            Call::Resume => {
                let paused = matches!(self.player.travel, Travel::Paused { .. } | Travel::Playing { .. });
                prop_assert_eq!(self.player.resume(now).is_ok(), paused);
            }
            Call::Stop => self.player.halt(at),
            Call::Seek(to) => {
                if let Ok(at) = goal(Unit::Millis, &self.clip, to) {
                    self.player.halt(at);
                }
            }
            Call::Wait => {}
        }
        Ok(())
    }
}

proptest! {
    /// どんな順の命令をどんな間隔で出しても、聞こえる音は data の続きで、抜けも繰り返しも無い。位置は長さを越えず、フレームの境にある。
    #[test]
    fn the_same_audio_is_heard_whenever_it_is_advanced(calls in proptest::collection::vec((call(), 0..400_000_000_u64), 1..40)) {
        let mut world = World { clip: clip(), player: Player { travel: Travel::Stopped { at: 0 }, end: 0, heard: 0 }, expected: 0, now: 0 };
        for (call, passed) in calls {
            world.now = world.now.saturating_add(passed);
            world.run(call)?;
            let at = world.player.position(world.clip.pcm, Instant::from_nanos(world.now));
            prop_assert!(at <= world.clip.len && at.is_multiple_of(2), "{at}");
        }
        // 鳴っていれば、十分に待てば終わりまで聞こえる。
        world.now = world.now.saturating_add(10_000_000_000);
        let playing = matches!(world.player.travel, Travel::Playing { .. });
        world.advance()?;
        if playing {
            prop_assert_eq!((world.expected, world.player.travel), (world.player.end, Travel::Stopped { at: world.player.end }));
        }
    }
}

/// 百ミリ秒ずつ音を渡し、終わりの時刻に終わりの位置で止まる。
#[test]
fn a_play_runs_to_its_end() {
    let clip = clip();
    let mut player = Player { travel: Travel::Stopped { at: 0 }, end: 0, heard: 0 };
    let start = Instant::from_nanos(5);
    assert_eq!(player.advance(&clip, start), None);
    player.start(Segment { from: 0, to: 2000 }, start);
    let mut now = start;
    let mut lengths = Vec::new();
    while let Some(Step { bytes, next }) = player.advance(&clip, now) {
        lengths.push(bytes.len());
        now = match next {
            Some(next) => next,
            None => now,
        };
    }
    assert_eq!((lengths, now, player.travel), (vec![0, 800, 800, 400], Instant::from_nanos(250_000_005), Travel::Stopped { at: 2000 }));
}

/// 範囲は今の単位で長さと比べ、始まりは終わりを越えない。
#[test]
fn ranges_are_checked_in_the_unit() {
    let clip = clip();
    let reach = |from, to| range(Unit::Millis, &clip, 6, Reach { from, to });
    assert_eq!(reach(Some(50), Some(100)), Ok(Segment { from: 400, to: 800 }));
    assert_eq!(reach(None, None), Ok(Segment { from: 6, to: 2000 }));
    assert_eq!(reach(Some(100), Some(50)), Err(Code::OutOfRange));
    assert_eq!(reach(Some(0), Some(251)), Err(Code::OutOfRange));
    assert_eq!([Goal::End, Goal::At(250), Goal::At(1000)].map(|to| goal(Unit::Millis, &clip, to)), [Ok(2000), Ok(2000), Err(Code::OutOfRange)]);
    assert_eq!(goal(Unit::Samples, &clip, Goal::At(1000)), Ok(2000));
}
