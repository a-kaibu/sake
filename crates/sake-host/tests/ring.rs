//! ホストへ渡す音の列 (`sake_host::ring::Ring`)。
//!
//! - 性質試験: 待ち行列の模型と同じ順で出し、足りない分は無音で埋めて数え、溢れた分は捨てて数える。
//! - callback の側 (`Ring::pull`) は確保しない (確保を数える割り当て器で確かめる)。

#[cfg(test)]
mod ring {
    use std::collections::VecDeque;

    use proptest::prelude::*;
    use sake_host::ring::Ring;

    /// `run` の間にこのスレッドが確保・解放した回数。
    fn allocations(run: impl FnOnce()) -> u64 {
        allocation_counter::measure(run).count_total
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
                prop_assert_eq!(ring.is_empty(), model.is_empty());
                prop_assert_eq!(ring.underrun(), underrun);
                prop_assert_eq!(ring.dropped(), dropped);
            }
        }

    }
}
