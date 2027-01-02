//! 登録の性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use sake_winapi::encoding::Encoding;

use super::{Sources, Texts};

proptest! {
    #[test]
    fn prop_handles_are_distinct_until_closed(count in 1_usize..20) {
        let mut sources = Sources::default();
        let mut handles = Vec::new();
        for index in 0..count {
            let (handle, first) = sources.register().expect("数がある");
            prop_assert_eq!(first, index == 0);
            prop_assert!(handle != 0 && !handles.contains(&handle));
            handles.push(handle);
        }
        for handle in &handles {
            prop_assert!(sources.is_open(*handle));
            prop_assert_eq!(sources.close(*handle), Answer::new(1));
            prop_assert!(!sources.is_open(*handle));
            prop_assert_eq!(sources.close(*handle), Answer::fail(WinError::INVALID_HANDLE, 0));
        }
    }
}

/// Windows 実機 (guest/eventsrc.golden の longest) が記録した、成る一番長い一つ目の文字列の字数。二つ目からの文字列の字数と
/// データのバイト数ごと。
#[test]
fn the_recorded_longest_strings_fit() {
    let recorded: [(&[usize], u32, usize); 13] = [
        (&[], 0, 0x7FDB),
        (&[0], 0, 0x7FDA),
        (&[0, 0], 0, 0x7FD9),
        (&[1000], 0, 0x7BF2),
        (&[], 1, 0x7FDA),
        (&[], 2, 0x7FDA),
        (&[], 3, 0x7FD9),
        (&[], 4, 0x7FD9),
        (&[], 7, 0x7FD7),
        (&[], 8, 0x7FD7),
        (&[], 9, 0x7FD6),
        (&[], 1000, 0x7DE7),
        (&[], 61440, 0x07DB),
    ];
    for (others, data, longest) in recorded {
        for (length, large) in [(longest, false), (longest.saturating_add(1), true)] {
            for encoding in [Encoding::Ansi, Encoding::Wide] {
                let mut texts = Texts::default().with(Some(length), encoding, true);
                for other in others {
                    texts = texts.with(Some(*other), encoding, true);
                }
                assert_eq!(texts.too_large(data), Some(large), "{others:?} {data} {length}");
            }
        }
    }
}
