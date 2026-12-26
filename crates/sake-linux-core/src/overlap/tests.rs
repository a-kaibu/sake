use proptest::prelude::*;

use super::carried;

/// 一つのファイルの中で、`source` から `target` へ前から一バイトずつ写したもの。
fn forward(file: &[u8], source: usize, target: usize, count: usize) -> Vec<u8> {
    let mut file = file.to_vec();
    file.resize(file.len().max(target.saturating_add(count)), 0);
    for step in 0..count {
        let byte = file[source.saturating_add(step)];
        file[target.saturating_add(step)] = byte;
    }
    file
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn later_bytes_repeat_the_first_ones(file in prop::collection::vec(any::<u8>(), 1..64), source in 0_usize..32, distance in 0_usize..32, count in 0_usize..64) {
        let source = source.min(file.len());
        let count = count.min(file.len().saturating_sub(source));
        let target = source.saturating_add(distance);
        let mut data = file[source..source.saturating_add(count)].to_vec();
        carried(&mut data, distance);
        // (重ならないか、同じ所なら、読んだまま)
        let expected = forward(&file, source, target, count);
        let expected = &expected[target..target.saturating_add(count)];
        if distance > 0 {
            prop_assert_eq!(data.as_slice(), expected);
        } else {
            prop_assert_eq!(data.as_slice(), &file[source..source.saturating_add(count)]);
        }
    }
}
