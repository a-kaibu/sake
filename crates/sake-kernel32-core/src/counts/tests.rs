use proptest::prelude::*;

use super::{BitAt, Digit16, InPage, Padded, Per, Tens, Terminated, Times, Cells, Clusters, Grown, Hex4, Packed, Quad, Scrambled, Shifted, Slot, Stepped, Units, Remaining, Common, Room, Word, Pcm, Stamp, Twice, Bit, Allowance, Halves16, Halves32, Numbered, RoundDown, RoundUp, Since, Tally, Without};

proptest! {
    #[test]
    fn whole_units_fit_in_the_value(value: u64, unit in 1u64..1_000_000) {
        let whole = Per { value, unit }.whole();
        let left = u128::from(value).checked_sub(u128::from(whole).saturating_mul(u128::from(unit)));
        prop_assert!(left.is_some_and(|left| left < u128::from(unit)));
        prop_assert_eq!(Per { value, unit: 0 }.whole(), 0);
    }

    #[test]
    fn times_add_up_the_same_amount(value: u64, times: u32) {
        let exact = u128::from(value).saturating_mul(u128::from(times));
        prop_assert_eq!(u128::from(Times { value, times }.total()), exact.min(u128::from(u64::MAX)));
    }

    #[test]
    fn a_terminated_block_has_room_for_the_zero(count: u32, least: u32, width in 1u32..4) {
        let exact = u64::from(count).saturating_add(1).max(u64::from(least)).saturating_mul(u64::from(width));
        let size = u64::from(count).checked_add(1).and_then(|_| u32::try_from(exact).ok()).filter(|_| count < u32::MAX);
        prop_assert_eq!(Terminated { count, least, width }.size(), size);
    }

    #[test]
    fn padding_never_shrinks(len: usize, least: usize, more: usize) {
        prop_assert_eq!(Padded { len, least, more }.total(), if len > least { len.checked_add(more) } else { least.checked_add(more) });
    }

    #[test]
    fn the_rest_of_a_page_ends_at_the_next(at: u32) {
        let rest = InPage(at).rest();
        prop_assert!((1..=0x1000).contains(&rest));
        prop_assert_eq!(u64::from(at).saturating_add(u64::from(rest)).checked_rem(0x1000), Some(0));
    }

    #[test]
    fn a_bit_mask_has_one_bit(at: u32) {
        let mask = BitAt(at).mask();
        prop_assert_eq!(mask.count_ones(), 1);
        prop_assert_eq!(Some(mask.trailing_zeros()), at.checked_rem(32));
    }

    #[test]
    fn short_digits_stop_at_their_limit(number: u32) {
        let read = number.to_string().bytes().try_fold(0, |value, digit| Digit16 { value, digit }.read());
        prop_assert_eq!(read, u16::try_from(number).ok());
    }

    #[test]
    fn tens_and_ones_make_a_number(first in 0u32..10, second in 0u32..10) {
        prop_assert_eq!(format!("{first}{second}").parse::<u32>().ok(), Some(Tens { first, second }.value()));
    }

    #[test]
    fn a_quad_splits_into_its_halves(value: u64) {
        prop_assert_eq!(Quad(value).halves().quad(), value);
    }

    #[test]
    fn grown_lengths_add_up(len: usize, more: usize) {
        prop_assert_eq!(Some(Grown { len, more }.total()), len.checked_add(more).or(Some(usize::MAX)));
    }

    #[test]
    fn a_slot_is_found_at_its_index(table: u32, index: u32, width in 0u32..16) {
        let exact = u64::from(index).saturating_mul(u64::from(width)).saturating_add(u64::from(table));
        prop_assert_eq!(Slot { table, index, width }.address().map(u64::from), u32::try_from(exact).ok().map(u64::from));
    }

    #[test]
    fn units_count_every_element(count: usize, per: usize) {
        prop_assert_eq!(Units { count, per }.total(), count.checked_mul(per));
    }

    #[test]
    fn shifting_right_divides_by_a_power_of_two(value: u32, by in 0u32..40) {
        let power = 1u32.checked_shl(by);
        prop_assert_eq!(Shifted { value, by }.right(), power.and_then(|power| value.checked_div(power)));
    }

    #[test]
    fn clusters_hold_all_their_bytes(clusters: u32, sectors: u32, bytes: u32) {
        let exact = u128::from(clusters).saturating_mul(u128::from(sectors)).saturating_mul(u128::from(bytes));
        prop_assert_eq!(u128::from(Clusters { clusters, sectors, bytes }.total()), exact.min(u128::from(u64::MAX)));
    }

    #[test]
    fn decoding_undoes_encoding(value: u32, cookie: u32) {
        let encoded = Scrambled { value, cookie }.encoded();
        prop_assert_eq!(Scrambled { value: encoded, cookie }.decoded(), value);
    }

    #[test]
    fn a_stepped_time_is_a_multiple(ticks: u64, step in 1u64..1_000_000) {
        let floor = Stepped { ticks, step }.floor();
        prop_assert!(floor <= ticks && ticks.saturating_sub(floor) < step && floor.checked_rem(step) == Some(0));
        prop_assert_eq!(Stepped { ticks, step: 0 }.floor(), ticks);
    }

    #[test]
    fn a_packed_version_keeps_its_parts(major: u8, minor: u8, build: u16) {
        let word = Packed { major: u32::from(major), minor: u32::from(minor), build: u32::from(build) }.word().to_le_bytes();
        let [low, high] = build.to_le_bytes();
        prop_assert_eq!(word, [major, minor, low, high]);
    }

    #[test]
    fn hex_digits_match_the_formatter(value: u32) {
        let low = value & 0xFFFF;
        prop_assert_eq!(Hex4(value).digits().to_vec(), format!("{low:04x}").into_bytes());
    }

    #[test]
    fn the_remainder_is_what_is_not_done(total: u32, done: u32) {
        let left = Remaining { total, done }.left();
        prop_assert_eq!(left == 0, done >= total);
        prop_assert_eq!(left.saturating_add(done), total.max(done));
    }

    #[test]
    fn cells_take_their_width_each(count: usize, width: usize) {
        prop_assert_eq!(Some(Cells { count, width }.bytes()), count.checked_mul(width).or(Some(usize::MAX)));
        prop_assert_eq!(Cells { count, width }.terminated_bytes(), Cells { count: count.saturating_add(1), width }.bytes());
    }

    #[test]
    fn room_left_is_what_is_not_used(capacity: usize, used: usize) {
        let left = Room { capacity, used }.left();
        prop_assert_eq!(left == 0, used >= capacity);
        prop_assert_eq!(left.saturating_add(used), capacity.max(used));
    }

    #[test]
    fn a_word_splits_into_its_halves(value: u32) {
        let word = Word(value);
        prop_assert_eq!(Some(word.low()), value.checked_rem(0x1_0000));
        prop_assert_eq!(Some(word.high()), value.checked_div(0x1_0000));
        prop_assert_eq!(Some(word.low_byte()), value.checked_rem(0x100));
    }

    #[test]
    fn a_second_of_sound_has_every_sample(rate: u32, channels: u16, sample_bytes: u16) {
        let exact = u128::from(rate).saturating_mul(u128::from(channels)).saturating_mul(u128::from(sample_bytes));
        prop_assert_eq!(u128::from(Pcm { rate, channels, sample_bytes }.bytes_per_second()), exact.min(u128::from(u32::MAX)));
    }

    #[test]
    fn stamps_differ_by_address(magic: u32, one: u32, other: u32) {
        prop_assert_eq!(Stamp { magic, at: one }.value() == Stamp { magic, at: other }.value(), one == other);
    }

    #[test]
    fn twice_is_the_sum_with_itself(size: u32) {
        prop_assert_eq!(Twice(size).total(), size.saturating_add(size));
    }

    #[test]
    fn common_bits_are_in_both(one: u8, other: u8) {
        for index in 0..8 {
            let both = Bit { mask: one, index }.is_set() && Bit { mask: other, index }.is_set();
            prop_assert_eq!(Bit { mask: Common { one, other }.mask(), index }.is_set(), both);
        }
    }

    #[test]
    fn removed_members_are_gone(bits: u64, mask: u64) {
        let left = Without { bits, mask }.apply();
        prop_assert_eq!(left & mask, 0);
        prop_assert_eq!(left | (bits & mask), bits);
    }

    #[test]
    fn tallies_and_spans_saturate(a: u64, b: u64) {
        prop_assert_eq!(Tally { sum: a, more: b }.total(), a.saturating_add(b));
        prop_assert_eq!(Since { from: a, to: b }.passed(), b.saturating_sub(a));
    }

    #[test]
    fn a_budget_stays_under_both_limits(granted: u64, limit: u64, used: u64) {
        let allowed = Allowance { granted, limit, used }.allowed();
        prop_assert!(allowed <= granted && allowed <= limit.saturating_sub(used));
        prop_assert!(allowed == granted || allowed == limit.saturating_sub(used));
    }

    #[test]
    fn halves_pack_into_words(high: u16, low: u16, small: u32, big: u32) {
        let word = Halves16 { high, low }.word().to_le_bytes();
        let [a, b] = low.to_le_bytes();
        let [c, d] = high.to_le_bytes();
        prop_assert_eq!(word, [a, b, c, d]);
        let quad = Halves32 { low: small, high: big }.quad();
        prop_assert_eq!(quad, u64::from(big).saturating_mul(1 << 32).saturating_add(u64::from(small)));
    }

    #[test]
    fn rounding_up_reaches_the_next_multiple(value: u32, unit in 1u32..0x1_0000) {
        let rounded = u64::from(value).div_ceil(u64::from(unit)).saturating_mul(u64::from(unit));
        prop_assert_eq!(RoundUp { value, unit }.apply().map(u64::from), u32::try_from(rounded).ok().map(u64::from));
        prop_assert_eq!(RoundUp { value, unit: 0 }.apply(), (value == 0).then_some(0));
    }

    #[test]
    fn rounding_down_reaches_the_last_multiple(value: u32, shift in 0u32..16) {
        let align = 1u32 << shift;
        let down = RoundDown { value, align }.apply();
        prop_assert!(down <= value && value.saturating_sub(down) < align);
        prop_assert_eq!(down.checked_rem(align), Some(0));
    }

    #[test]
    fn handles_and_indexes_agree(index in 0u32..0x1000_0000, low in 0u32..4) {
        let value = Numbered::of_index(index);
        prop_assert!(value.is_some_and(|value| Numbered(value.saturating_add(low)).index() == Some(index)));
        prop_assert_eq!(Numbered(low).index(), None);
        prop_assert_eq!(Numbered::of_index(u32::MAX), None);
    }

    #[test]
    fn a_bit_is_read_at_its_index(mask: u8, index: u8) {
        let expected = 1u8.checked_shl(u32::from(index)).is_some_and(|bit| mask & bit != 0);
        prop_assert_eq!(Bit { mask, index }.is_set(), expected);
    }
}
