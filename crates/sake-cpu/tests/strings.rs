//! SSE4.2 の文字列の比較は、SDM の表 (欄の組ごとの比べた答えを、終わった欄の規則で上書きしてから畳む) と同じ答えになる。

#[cfg(test)]
mod definitions {
    use proptest::prelude::*;
    use sake_cpu::Flags;
    use sake_cpu::sse::strings::{Control, Text};
    use sake_isa::Operands;

    /// 欄の列。
    fn elements(control: Control, value: u128) -> Vec<i64> {
        let bytes = value.to_le_bytes();
        match control.0 & 3 {
            0 => bytes.iter().map(|byte| i64::from(*byte)).collect(),
            2 => bytes.iter().map(|byte| i64::from(byte.cast_signed())).collect(),
            1 => bytes.as_chunks::<2>().0.iter().map(|word| i64::from(u16::from_le_bytes(*word))).collect(),
            _ => bytes.as_chunks::<2>().0.iter().map(|word| i64::from(i16::from_le_bytes(*word))).collect(),
        }
    }

    /// 二つ目の欄 `j` と一つ目の欄 `i` の組の答え。終わった欄の組は、比べ方ごとに決まった値になる。
    fn cell(aggregation: u8, a: &[i64], b: &[i64], (valid_a, valid_b): (usize, usize), i: usize, j: usize) -> bool {
        let compared = match aggregation {
            1 if i.is_multiple_of(2) => b[j] >= a[i],
            1 => b[j] <= a[i],
            _ => a[i] == b[j],
        };
        match (i < valid_a, j < valid_b) {
            (true, true) => compared,
            (true, false) => false,
            (false, true) => aggregation == 3,
            (false, false) => aggregation >= 2,
        }
    }

    fn model(control: Control, strings: Operands<Text>) -> u16 {
        let (a, b) = (elements(control, strings.a.value), elements(control, strings.b.value));
        let n = a.len();
        let valid = (usize::try_from(strings.a.length).unwrap(), usize::try_from(strings.b.length).unwrap());
        let aggregation = control.0 >> 2 & 3;
        let bit = |i, j| cell(aggregation, &a, &b, valid, i, j);
        let found = |j: usize| match aggregation {
            0 => (0..n).any(|i| bit(i, j)),
            1 => (0..n / 2).any(|pair| bit(2 * pair, j) && bit(2 * pair + 1, j)),
            2 => bit(j, j),
            _ => (0..n - j).all(|i| bit(i, j + i)),
        };
        (0..n).fold(0, |result, j| {
            let flipped = match control.0 >> 4 & 3 {
                1 => !found(j),
                3 => found(j) != (j < valid.1),
                _ => found(j),
            };
            result | u16::from(flipped) << j
        })
    }

    /// 一致と終端が起きるよう、少ない種類のバイトを並べる。
    fn text() -> impl Strategy<Value = u128> {
        proptest::array::uniform16(prop_oneof![Just(0u8), Just(1), Just(b'a'), Just(b'b'), Just(0x80), Just(0xFF), any::<u8>()]).prop_map(u128::from_le_bytes)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4_000))]

        #[test]
        fn string_comparisons_match_the_definitions(control in any::<u8>(), a in text(), b in text(), counts in (-40i64..40, -40i64..40)) {
            let control = Control(control);
            let n = control.elements();
            prop_assert_eq!(n, if control.0 & 1 == 0 { 16 } else { 8 });
            let zero = |value| elements(control, value).iter().position(|element| *element == 0).map_or(n, |at| u32::try_from(at).unwrap());
            prop_assert_eq!(control.terminated(a), Text { value: a, length: zero(a) });
            let limited = |count: i64| u32::try_from(count.unsigned_abs().min(u64::from(n))).unwrap();
            prop_assert_eq!(control.counted(b, counts.1), Text { value: b, length: limited(counts.1) });
            prop_assert_eq!(control.counted(a, i64::MIN), Text { value: a, length: n });

            for strings in [
                Operands { a: control.terminated(a), b: control.terminated(b) },
                Operands { a: control.counted(a, counts.0), b: control.counted(b, counts.1) },
            ] {
                let (result, update) = control.compare(strings);
                prop_assert_eq!(result, model(control, strings));
                let flags = [(result != 0, Flags::CF), (strings.b.length < n, Flags::ZF), (strings.a.length < n, Flags::SF), (result % 2 == 1, Flags::OF)];
                prop_assert_eq!(update.mask(), Flags::STATUS);
                prop_assert_eq!(update.value(), flags.iter().filter(|(set, _)| *set).map(|(_, flag)| flag).sum::<u32>());

                let set: Vec<u32> = (0..n).filter(|at| result >> at & 1 != 0).collect();
                let chosen = if control.0 & 0x40 == 0 { set.first() } else { set.last() };
                prop_assert_eq!(control.index(result), chosen.copied().unwrap_or(n));
                let width = 128 / n;
                let expanded = set.iter().fold(0u128, |mask, at| mask | ((1u128 << width) - 1) << (at * width));
                prop_assert_eq!(control.mask(result), if control.0 & 0x40 == 0 { u128::from(result) } else { expanded });
            }
        }
    }
}
