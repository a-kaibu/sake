use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

use super::{Array, MEMORY_STEP, MOST_MEMORY, RAMP, Registers, Span, TEXTURE_MEMORY, dword_bytes, identity_ramp, known_version, texture_memory_left, total};

proptest! {
    /// どの色のどの番号も、番号そのまま。
    #[test]
    fn the_first_ramp_is_the_identity(color in 0usize..3, value in 0usize..256) {
        let ramp = identity_ramp();
        prop_assert_eq!(ramp.len(), RAMP);
        let word = ramp.get(color.wrapping_mul(128).wrapping_add(value / 2)).copied();
        let half = word.map(|word| if value % 2 == 0 { word & 0xFFFF } else { word >> 16 });
        prop_assert_eq!(half.and_then(|half| usize::try_from(half).ok()), Some(value));
    }

    #[test]
    fn an_element_is_where_wide_arithmetic_puts_it(base in any::<u32>(), stride in any::<u32>(), index in any::<u32>()) {
        let wide = u128::from(index).wrapping_mul(u128::from(stride)).wrapping_add(u128::from(base));
        prop_assert_eq!(Array { base, stride }.at(index), u32::try_from(wide).ok());
    }

    #[test]
    fn words_take_four_bytes_each(count in any::<u32>()) {
        let wide = u64::from(count).saturating_mul(4).min(u64::from(u32::MAX));
        prop_assert_eq!(u64::from(dword_bytes(count)), wide);
    }

    #[test]
    fn a_span_ends_inside_the_registers(count in 0u32..512, width in 1u32..8, first in 0u32..512, asked in 0u32..512) {
        let registers = Registers { count, width };
        let wide = u64::from(first).saturating_add(u64::from(asked));
        prop_assert_eq!(registers.end(Span { first, count: asked }).map(u64::from), (wide <= u64::from(count)).then_some(wide));
        prop_assert_eq!(u64::from(registers.words(asked)), u64::from(asked).saturating_mul(u64::from(width)));
    }

    #[test]
    fn the_total_is_the_sum(lengths in proptest::collection::vec(any::<u32>(), 0..16)) {
        let sum = lengths.iter().map(|length| u128::from(*length)).sum::<u128>();
        prop_assert_eq!(u128::from(total(lengths)), sum);
    }

    #[test]
    fn the_memory_left_is_a_whole_step(used in any::<u64>()) {
        let left = u64::from(texture_memory_left(used));
        prop_assert_eq!(left % MEMORY_STEP, 0);
        prop_assert!(left <= MOST_MEMORY);
        let exact = TEXTURE_MEMORY.saturating_sub(used).min(MOST_MEMORY);
        prop_assert!(left.abs_diff(exact) <= MEMORY_STEP / 2);
    }
}

#[test]
fn only_the_measured_versions_are_known() {
    let known: Vec<u32> = (0..1000).chain((0..1000).map(|version| version | 0x8000_0000)).filter(|&version| known_version(version)).collect();
    assert_eq!(known, [31, 32, 220, 0x8000_001F, 0x8000_0020]);
}
