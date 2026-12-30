use proptest::prelude::*;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};

use super::check_sum_mapped_file;

/// 像の番地。
const IMAGE: Va = Va::new(0x1000);
/// 欄の検査和の出力先。
const FIELD: Va = Va::new(0x10);
/// 計算した検査和の出力先。
const SUM: Va = Va::new(0x20);

proptest! {
    #[test]
    fn the_checksum_of_an_image_without_a_header_is_the_word_sum(words in prop::collection::vec(0_u16..0x100, 1..64)) {
        let mut memory: sake_ordered::BTreeMap<u32, u8> = (0x10..0x2000).map(|at| (at, 0)).collect();
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let mut guest = Guest::sole(&mut memory);
        guest.write(IMAGE, &bytes).unwrap();
        let length = sake_num::len32(bytes.len()).unwrap();
        let answer = check_sum_mapped_file(guest, (IMAGE, DataLength(length), FIELD, SUM)).unwrap();
        let mut guest = Guest::sole(&mut memory);
        let total = words.iter().fold(0_u32, |total, word| total.wrapping_add(u32::from(*word))).wrapping_add(length);
        prop_assert_eq!(answer.value, 0);
        prop_assert_eq!(u32::from_le_bytes(guest.read::<4>(SUM).unwrap()), total);
    }
}
