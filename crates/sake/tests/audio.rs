//! 音声: Windows と比べるシナリオ、PCM の形式の確かめと、ホストへ渡す列 (sake::svc::audio::Ring)。
//!
//! - 列の性質試験: 待ち行列の模型と同じ順で出し、足りない分は無音で埋めて数え、溢れた分は捨てて
//!   数える。
//! - callback の側 (Ring::pull) は確保しない (確保を数える割り当て器で確かめる)。

#[cfg(test)]
mod audio {
    use std::collections::VecDeque;

    use proptest::prelude::*;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_windows::Run;
    use sake::run::Options;
    use sake::svc::audio::Ring;
    use sake_winmm::device::{FormatError, Pcm, WaveFormat};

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

    }
}
