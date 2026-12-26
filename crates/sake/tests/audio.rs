//! 音声: 仮想の出力装置 (sake_winmm::device) とホストへ渡す列 (sake::svc::audio::Ring)。
//!
//! - 装置の性質試験: 無作為な送り出し・時刻の進み・一時停止・再開・リセットの列の上で、位置は
//!   減らず (リセットを除く)、送った量を超えず、一時停止の間と空の間 (underrun) は止まる。
//!   バッファは送った順に、その終わりまで消費されたときにだけ返る。鳴らした区間の長さの和は
//!   位置の進みと同じ。次に返る時刻の 1 ns 前には返らず、その時刻には返る。
//! - 列の性質試験: 待ち行列の模型と同じ順で出し、足りない分は無音で埋めて数え、溢れた分は捨てて
//!   数える。
//! - callback の側 (Ring::pull) は確保しない (確保を数える割り当て器で確かめる)。

#[cfg(test)]
mod audio {
    use std::collections::VecDeque;

    use kome::Instant;
    use proptest::prelude::*;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_windows::Run;
    use sake::run::Options;
    use sake::svc::audio::Ring;
    use sake_winmm::device::{Clock, Device, FormatError, Pcm, WaveFormat};

    /// 音声の縦断シナリオ (問い合わせ、開く・閉じる、準備、送る、一時停止と再開、位置、underrun、
    /// リセット、CALLBACK_EVENT・CALLBACK_WINDOW・CALLBACK_FUNCTION の通知) が、仮想の音声装置を
    /// 入れた Windows 実機の出力と同じ。
    #[test]
    fn the_audio_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(sake_testkit::AUDIO, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: sake_testkit::AUDIO_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(sake_testkit::AUDIO_GOLDEN));
        assert!(host.stderr().is_empty());
    }

    /// `run` の間にこのスレッドが確保・解放した回数。
    fn allocations(run: impl FnOnce()) -> u64 {
        allocation_counter::measure(run).count_total
    }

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

    #[test]
    fn formats_are_checked() {
        for (tag, channels, rate, bytes, block, bits) in [(2, 1, 8000, 16000, 2, 16), (1, 1, 8000, 16000, 3, 16), (1, 1, 8000, 8000, 2, 16), (1, 1, 8000, 24000, 3, 24), (1, 0, 8000, 0, 0, 16)] {
            assert_eq!(Pcm::new(WaveFormat { tag, channels, rate, avg: bytes, block, bits }), Err(FormatError::Bad), "{tag} {channels} {rate} {bytes} {block} {bits}");
        }
        assert!(matches!(Pcm::new(WaveFormat { tag: 1, channels: 6, rate: 8000, avg: 96000, block: 12, bits: 16 }), Err(FormatError::ManyChannels)));
        assert!(Pcm::new(WaveFormat { tag: 1, channels: 2, rate: 44100, avg: 176_400, block: 4, bits: 16 }).is_ok());
    }

    #[test]
    fn pulling_does_not_allocate() {
        let mut ring = Ring::new(4096, 0x80);
        ring.push(&[1u8; 1000]);
        let mut out = [0u8; 1500];
        let count = allocations(|| {
            ring.pull(&mut out);
            ring.pull(&mut out);
        });
        assert_eq!(count, 0);
        // 数える仕組みそのものが確保を数えること。
        assert!(allocations(|| drop(std::hint::black_box(vec![0u8; 16]))) > 0);
        assert_eq!(ring.underrun(), 2000);
        assert!(out.iter().all(|&byte| byte == 0x80));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

        #[test]
        fn the_ring_is_a_bounded_queue(capacity in 1usize..64, ops in prop::collection::vec((any::<bool>(), prop::collection::vec(any::<u8>(), 0..40)), 1..40)) {
            let mut ring = Ring::new(capacity, 7);
            let mut model: VecDeque<u8> = VecDeque::new();
            let (mut underrun, mut dropped) = (0u64, 0u64);
            for (push, bytes) in ops {
                if push {
                    let room = capacity.wrapping_sub(model.len());
                    let taken = bytes.len().min(room);
                    model.extend(&bytes[..taken]);
                    dropped = dropped.wrapping_add(u64::try_from(bytes.len().wrapping_sub(taken)).unwrap());
                    prop_assert_eq!(ring.push(&bytes), taken);
                } else {
                    let mut out = vec![0u8; bytes.len()];
                    prop_assert_eq!(allocations(|| ring.pull(&mut out)), 0);
                    for byte in out {
                        if let Some(expected) = model.pop_front() { prop_assert_eq!(byte, expected) } else {
                            prop_assert_eq!(byte, 7);
                            underrun = underrun.wrapping_add(1);
                        }
                    }
                }
                prop_assert_eq!(ring.len(), model.len());
                prop_assert_eq!(ring.underrun(), underrun);
                prop_assert_eq!(ring.dropped(), dropped);
            }
        }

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
                        device.write(next_header, next_header.wrapping_mul(16), len, settled);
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
                    Op::Write(frames) => device.write(1, 0x1000, frames.wrapping_mul(u32::from(pcm.block())), settled),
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
            device.write(1, 0x1000, len, settled);
            let expected = u64::try_from(u128::from(nanos).wrapping_mul(u128::from(pcm.rate())).wrapping_div(1_000_000_000)).unwrap().wrapping_mul(u64::from(pcm.block()));
            prop_assert_eq!(device.position(Instant::from_nanos(start.wrapping_add(nanos))), expected.min(u64::from(len)));
        }
    }
}
