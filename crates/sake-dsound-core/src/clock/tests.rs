//! 時と量の計算の性質。

use proptest::prelude::*;

use super::{Depth, Memory, Nanos, Ring, Shape, Speed, Total, average, frame_size, notes_len, since};

proptest! {
    #[test]
    fn a_second_plays_a_second_of_bytes(frequency in 1..400_000u32, align in 1..64u16) {
        let speed = Speed::of(frequency, align);
        prop_assert_eq!(speed.0, u64::from(frequency).saturating_mul(u64::from(align)));
        prop_assert_eq!(speed.advanced(Nanos(1_000_000_000)), speed.0);
        prop_assert!(speed.advanced(Nanos(999_999_999)) < speed.0);
    }

    #[test]
    fn waiting_for_bytes_plays_them(bytes in 0..1_u64 << 32, speed in 1..100_000_000u64) {
        let speed = Speed(speed);
        let nanos = speed.needs(bytes);
        prop_assert!(speed.advanced(nanos) >= bytes);
        prop_assert!(nanos.0 == 0 || speed.advanced(Nanos(nanos.0.saturating_sub(1))) < bytes);
        prop_assert_eq!(Speed(0).needs(bytes), Nanos(u64::MAX));
    }

    #[test]
    fn the_write_position_stays_inside(position: u32, speed in 0..100_000_000u64, size in 1..u32::MAX) {
        prop_assert!(Ring(size).write_position(position, Speed(speed)) < size);
        prop_assert_eq!(Ring(0).write_position(position, Speed(speed)), 0);
    }

    #[test]
    fn totals_grow_by_what_played(base: u32, gone in 0..1_u64 << 40, before in 0..1_u64 << 40) {
        prop_assert_eq!(Total::from_base(base, gone).0, u64::from(base).saturating_add(gone));
        prop_assert_eq!(since(Total(before.saturating_add(gone)), Total(before)), gone);
        prop_assert_eq!(since(Total(before), Total(before.saturating_add(gone))), 0);
    }

    #[test]
    fn output_ends_on_frames_or_at_the_end(gone in 0..1_u64 << 40, size in 1..1_000_000u32, align in 1..16u16, looping: bool) {
        let (end, ended) = Ring(size).until(Total(gone), align, looping);
        if ended {
            prop_assert!(!looping && gone >= u64::from(size));
            prop_assert_eq!(end.0, u64::from(size));
        } else {
            prop_assert_eq!(end.0.checked_rem(u64::from(align)), Some(0));
            prop_assert!(end.0 <= gone && gone.saturating_sub(end.0) < u64::from(align));
        }
    }

    #[test]
    fn chunks_cover_the_range_without_wrapping(sent in 0..1_u64 << 30, more in 0..100_000u64, size in 1..5_000u32) {
        let ring = Ring(size);
        let mut at = Total(sent);
        let end = Total(sent.saturating_add(more));
        while at < end {
            let Some((from, count)) = ring.chunk(at, end) else { return Err(TestCaseError::fail("大きさ")) };
            prop_assert_eq!(Some(u64::from(from)), at.0.checked_rem(u64::from(size)));
            prop_assert!(count > 0 && from.saturating_add(count) <= size);
            at = at.passed(count);
        }
        prop_assert_eq!(at, end);
        prop_assert_eq!(Ring(0).chunk(Total(sent), end), None);
    }

    #[test]
    fn tails_and_times_add_back(size: u32, at: u32, now in 0..1_u64 << 62, nanos in 0..1_u64 << 62) {
        prop_assert_eq!(Ring(size).tail(at), size.saturating_sub(at));
        prop_assert_eq!(Nanos(nanos).after(now), now.checked_add(nanos));
        prop_assert_eq!(Nanos(now.saturating_add(nanos)).since(Nanos(now)), Nanos(nanos));
        prop_assert_eq!(Nanos(nanos.max(1)).after(u64::MAX), None);
    }

    #[test]
    fn addresses_round_trip(base: u32, ahead: u32) {
        let memory = Memory(base);
        prop_assert_eq!(memory.offset(memory.address(ahead)), ahead);
    }

    #[test]
    fn notes_are_pairs_of_words(count in 0..1_000_000u32) {
        prop_assert_eq!(notes_len(count), count.checked_mul(8));
        prop_assert_eq!(notes_len(u32::MAX), None);
    }

    #[test]
    fn pcm_shapes_are_framed(channels in 1..8u16, bytes in 1..4u16, rate in 100..200_000u32) {
        let bits = bytes.saturating_mul(8);
        let align = frame_size(channels, Depth(bits));
        let second = average(rate, align);
        let shape = Shape { channels, bits, rate, align, average: second };
        prop_assert!(shape.framed());
        let off = Shape { average: second.saturating_add(1), ..shape };
        prop_assert!(!off.framed());
    }
}
