//! 位置を 1 バイトずつ数えて、時刻を介さずに再生と通知の規則を確かめる。

use super::{Clocked, Scan, Seek, distance, position, travel};

#[test]
fn exhaustive_playback_cursors() {
    for size in 0u32..=32 {
        let (mut once, mut repeated) = (0u32, 0u32);
        for total in 0..=2048 {
            assert_eq!(position(size, total, false), once);
            assert_eq!(position(size, total, true), repeated);
            if once < size {
                once = once.saturating_add(1);
            }
            repeated = repeated.saturating_add(1);
            if repeated >= size {
                repeated = 0;
            }
        }
    }
    // u64::MAX = (2^32 - 1)(2^32 + 1)。先に u32 に切り詰める誤りも見つける。
    assert_eq!(position(u32::MAX, u64::MAX, true), 0);
    assert_eq!(position(u32::MAX, u64::from(u32::MAX).saturating_add(1), true), 1);
}

#[test]
fn exhaustive_notification_ranges() {
    for size in 1u32..=16 {
        for from in 0..size {
            for note in 0..size {
                let origin = usize::try_from(from).unwrap().saturating_add(1);
                let once = (0..size).skip(origin).position(|i| i == note);
                let repeated = (0..size).cycle().skip(origin).take(usize::try_from(size).unwrap()).position(|i| i == note);
                for (looping, index) in [(false, once), (true, repeated)] {
                    let distance = distance(Scan { size, from, looping }, note);
                    assert_eq!(distance, index.map(|n| u32::try_from(n).unwrap().saturating_add(1)));
                    for to in 0..size {
                        let (start, total, forward) = travel(Clocked { cursor: from, total: u64::from(size.saturating_add(from)), advanced: 0 }, Some(Seek { from, to }));
                        assert_eq!((start, total), (from, u64::from(to)));
                        let crossed = distance.is_some_and(|step| u64::from(step) <= forward);
                        assert_eq!(crossed, (from.saturating_add(1)..=to).any(|i| i == note));
                    }
                }
            }
        }
    }
    // offset + size が u32 からあふれても、通知はバッファ内の指定位置で起きる。
    assert_eq!(distance(Scan { size: 0x9000_0000, from: 0, looping: true }, 0x8000_0000), Some(0x8000_0000));
}
