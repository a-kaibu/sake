//! SHELLEXECUTEINFO の読み方の性質。Windows 実機との照合は guest/shellrun.c・guest/runas.c・guest/shellmask.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{Mask, Read, read, size};

/// `word` の形の構造体。
fn bytes(word: Word, mask: u32, fields: [u32; 5]) -> Vec<u8> {
    let mut all = vec![0xA5; usize::try_from(size(word)).unwrap()];
    all[..4].copy_from_slice(&size(word).to_le_bytes());
    all[4..8].copy_from_slice(&mask.to_le_bytes());
    let places = match word {
        Word::Narrow => [12, 16, 20, 24, 28],
        Word::Wide => [16, 24, 32, 40, 48],
    };
    for (at, value) in places.into_iter().zip(fields) {
        all[at..][..4].copy_from_slice(&value.to_le_bytes());
        if wide_address(word, at) {
            all[at..][4..8].fill(0);
        }
    }
    all
}

/// x64 の番地の欄か (nShow は 4 バイト)。
fn wide_address(word: Word, at: usize) -> bool {
    matches!(word, Word::Wide) && at != 48
}

/// 測った旗を一つずつ。
const FLAGS: [u32; 10] = [0x40, 0x100, 0x200, 0x400, 0x4000, 0x8000, 0x10_0000, 0x80_0000, 0x200_0000, 0x400_0000];

proptest! {
    #[test]
    fn prop_the_fields_are_read_from_their_places(wide in any::<bool>(), fields in any::<[u32; 5]>(), chosen in any::<[bool; 10]>(), unmeasured in 0u32..32, wrong in any::<u32>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let mask: u32 = FLAGS.iter().zip(chosen).filter(|(_, on)| *on).map(|(flag, _)| flag).sum();
        let good = bytes(word, mask, fields);
        let [verb, file, parameters, directory, show] = fields;
        let Some(Read::Asked(info)) = read(&good, word) else {
            return Err(TestCaseError::fail("読めない"));
        };
        prop_assert_eq!([info.verb, info.file, info.parameters, info.directory, info.show], [verb, file, parameters, directory, show]);
        prop_assert_eq!(info.mask, Mask(mask));
        prop_assert_eq!(info.mask.keeps_process(), chosen[0] && !(chosen[6] && !chosen[1]));
        prop_assert_eq!(info.mask.expands(), chosen[2]);
        prop_assert_eq!(info.mask.quiet(), chosen[3]);
        prop_assert_eq!(info.mask.pending(), chosen[6] && !chosen[1]);
        let other = 1u32 << unmeasured;
        if !FLAGS.contains(&other) {
            prop_assert_eq!(read(&bytes(word, mask | other, fields), word), None);
        }
        let mut resized = good.clone();
        if wrong != size(word) {
            resized[..4].copy_from_slice(&wrong.to_le_bytes());
            prop_assert_eq!(read(&resized, word), Some(Read::WrongSize));
        }
    }
}
