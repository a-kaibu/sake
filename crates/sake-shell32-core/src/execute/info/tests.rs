//! SHELLEXECUTEINFO の読み方の性質。Windows 実機との照合は guest/shellrun.c と guest/runas.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{Info, read, size};

/// `word` の形の構造体。
fn bytes(word: Word, fields: [u32; 5]) -> Vec<u8> {
    let mut all = vec![0; usize::try_from(size(word)).unwrap()];
    all[..4].copy_from_slice(&size(word).to_le_bytes());
    all[4..8].copy_from_slice(&0x0080_0540_u32.to_le_bytes());
    let places = match word {
        Word::Narrow => [12, 16, 20, 24, 28],
        Word::Wide => [16, 24, 32, 40, 48],
    };
    for (at, value) in places.into_iter().zip(fields) {
        all[at..][..4].copy_from_slice(&value.to_le_bytes());
    }
    all
}

proptest! {
    #[test]
    fn prop_only_the_measured_shape_is_read(wide in any::<bool>(), fields in any::<[u32; 5]>(), spoiled in 0usize..6, at in any::<prop::sample::Index>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let good = bytes(word, fields);
        let [verb, file, parameters, directory, show] = fields;
        let expected = Info { verb, file, parameters, directory, show };
        prop_assert_eq!(read(&good, word), Some(expected));
        let (instance, width) = if wide { (56, 8) } else { (32, 4) };
        let mut bad = good.clone();
        match spoiled {
            0 => bad[0] ^= 1,
            1 => bad[5] ^= 1,
            2 => bad[at.index(width).wrapping_add(instance)] = 1,
            // hProcess の前で切れた構造体は読まない。
            3 => bad.truncate(at.index(instance)),
            4 if wide => bad[20] = 1,
            _ => bad[4] ^= 1,
        }
        prop_assert_eq!(read(&bad, word), None);
    }
}
