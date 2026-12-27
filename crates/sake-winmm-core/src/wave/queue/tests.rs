//! waveOut の待ち行列の試験。

use std::collections::VecDeque;

use kome::Instant;
use proptest::prelude::*;

use super::{Buffer, Clock, Device};
use crate::wave::pcm::{Pcm, WaveFormat};

#[derive(Clone, Debug)]
enum Op {
    Write(u32),
    Advance(u64),
    Pause,
    Restart,
    Reset,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => (1u32..400).prop_map(Op::Write),
        4 => (0u64..80_000_000).prop_map(Op::Advance),
        1 => Just(Op::Pause),
        1 => Just(Op::Restart),
        1 => Just(Op::Reset),
    ]
}

fn pcm() -> impl Strategy<Value = Pcm> {
    (prop_oneof![Just(8000u32), Just(11025), Just(22050), Just(44100), Just(48000)], 1u16..=2, prop_oneof![Just(8u16), Just(16)]).prop_map(
        |(rate, channels, bits)| {
            let block = channels.wrapping_mul(bits.wrapping_div(8));
            Pcm::new(WaveFormat { tag: 1, channels, rate, avg: rate.wrapping_mul(u32::from(block)), block, bits }).unwrap()
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

    #[test]
    fn the_device_follows_the_clock(pcm in pcm(), ops in prop::collection::vec(op(), 1..50)) {
        let mut device = Device::new(pcm);
        let mut now = Instant::ZERO;
        let mut written: u64 = 0;
        let mut queue: VecDeque<(u32, u64)> = VecDeque::new();
        let mut next_header = 0x1000u32;
        let block = u64::from(pcm.block());
        let mut last = 0u64;
        for op in ops {
            match op {
                Op::Write(frames) => {
                    let (_, settled) = device.advance(now);
                    let len = frames.wrapping_mul(u32::from(pcm.block()));
                    written = written.wrapping_add(u64::from(len));
                    queue.push_back((next_header, written));
                    device.write(Buffer { header: next_header, data: next_header.wrapping_mul(16), len }, settled);
                    next_header = next_header.wrapping_add(1);
                }
                Op::Advance(nanos) => {
                    let before = device.position(now);
                    let paused = matches!(device.clock(), Clock::Paused { .. });
                    let due = device.next_due();
                    let target = Instant::from_nanos(now.nanos().wrapping_add(nanos));
                    if let Some(due) = due.filter(|due| *due <= target && due.nanos() > now.nanos()) {
                        // 期限の 1 ns 前には先頭は返らず、期限には返る。
                        let mut probe = device.clone();
                        let (early, _) = probe.advance(Instant::from_nanos(due.nanos().wrapping_sub(1)));
                        prop_assert!(!early.done.contains(&queue[0].0));
                        let mut probe = device.clone();
                        let (on_time, _) = probe.advance(due);
                        prop_assert_eq!(on_time.done.first().copied(), Some(queue[0].0));
                    }
                    now = target;
                    let (progress, _) = device.advance(now);
                    let after = device.position(now);
                    prop_assert!(after >= before);
                    prop_assert!(after <= written);
                    prop_assert_eq!(after.checked_rem(block).unwrap(), 0);
                    if paused {
                        prop_assert_eq!(after, before);
                    }
                    let played: u64 = progress.played.iter().map(|(_, len)| u64::from(*len)).sum();
                    prop_assert_eq!(played, after.wrapping_sub(last));
                    last = after;
                    for header in progress.done {
                        let (expected, end) = queue.pop_front().unwrap();
                        prop_assert_eq!(header, expected);
                        prop_assert!(end <= after);
                    }
                    if let Some((_, end)) = queue.front() {
                        prop_assert!(*end > after);
                    } else {
                        prop_assert!(!device.busy());
                        // 空の間 (underrun) は進まない。
                        let later = device.position(Instant::from_nanos(now.nanos().wrapping_add(1_000_000_000)));
                        prop_assert_eq!(later, after);
                    }
                }
                Op::Pause => {
                    let (progress, settled) = device.advance(now);
                    for header in progress.done {
                        prop_assert_eq!(Some(header), queue.pop_front().map(|(h, _)| h));
                    }
                    last = device.position(now);
                    prop_assert_eq!(settled.at(), now);
                    device.pause(settled);
                    prop_assert_eq!(device.position(now), last);
                }
                Op::Restart => {
                    let (progress, settled) = device.advance(now);
                    for header in progress.done {
                        prop_assert_eq!(Some(header), queue.pop_front().map(|(h, _)| h));
                    }
                    last = device.position(now);
                    device.restart(settled.at());
                    prop_assert_eq!(device.position(now), last);
                }
                Op::Reset => {
                    let (progress, _) = device.advance(now);
                    for header in progress.done {
                        prop_assert_eq!(Some(header), queue.pop_front().map(|(h, _)| h));
                    }
                    let returned = device.reset();
                    let expected: Vec<u32> = std::mem::take(&mut queue).into_iter().map(|(header, _)| header).collect();
                    prop_assert_eq!(returned, expected);
                    prop_assert_eq!(device.position(now), 0);
                    written = 0;
                    last = 0;
                }
            }
            // 列にあるのは、送ってまだ返っていないバッファだけ。
            for header in 0x1000..next_header {
                prop_assert_eq!(device.queued(header), queue.iter().any(|&(queued, _)| queued == header));
            }
        }
    }

    /// 鳴っている装置が送った量を鳴らし終えて止まるたびに、止まった回数を一つ数える (書いて・待って・
    /// 止めて・続けるのどの並びでも、鳴っている状態から止まった状態へ移った回数と同じ)。
    #[test]
    fn the_device_counts_each_time_it_runs_dry(pcm in pcm(), ops in prop::collection::vec(op(), 1..50)) {
        let mut device = Device::new(pcm);
        let mut now = Instant::ZERO;
        let mut starved = 0u64;
        for op in ops {
            if let Op::Advance(nanos) = op {
                now = Instant::from_nanos(now.nanos().wrapping_add(nanos));
            }
            let playing = matches!(device.clock(), Clock::Playing { .. });
            let (_, settled) = device.advance(now);
            if playing && matches!(device.clock(), Clock::Starved { .. }) {
                starved = starved.saturating_add(1);
            }
            prop_assert_eq!(device.starved(), starved);
            match op {
                Op::Write(frames) => device.write(Buffer { header: 1, data: 0x1000, len: frames.wrapping_mul(u32::from(pcm.block())) }, settled),
                Op::Pause => device.pause(settled),
                Op::Restart => device.restart(settled.at()),
                Op::Reset => {
                    device.reset();
                }
                Op::Advance(_) => {}
            }
        }
    }

    /// 止まらずに鳴っている間の位置は、鳴り始めてからの経過の整数のフレーム。
    #[test]
    fn playing_position_is_whole_frames_of_elapsed_time(pcm in pcm(), frames in 1u32..100_000, start in 0u64..1_000_000_000, nanos in 0u64..3_000_000_000) {
        let mut device = Device::new(pcm);
        let len = frames.wrapping_mul(u32::from(pcm.block()));
        let at = Instant::from_nanos(start);
        let (_, settled) = device.advance(at);
        device.write(Buffer { header: 1, data: 0x1000, len }, settled);
        let expected = u64::try_from(u128::from(nanos).wrapping_mul(u128::from(pcm.rate())).wrapping_div(1_000_000_000)).unwrap().wrapping_mul(u64::from(pcm.block()));
        prop_assert_eq!(device.position(Instant::from_nanos(start.wrapping_add(nanos))), expected.min(u64::from(len)));
    }
}
