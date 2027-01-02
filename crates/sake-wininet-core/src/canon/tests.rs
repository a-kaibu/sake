//! 書き換えの性質。

use proptest::prelude::*;
use sake_winapi::args::Flags;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::api::{internet_canonicalize_url_a, internet_canonicalize_url_w};
use super::{KNOWN_FLAGS, canonicalize};
use crate::crack::tests::url;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// どんな並びでも止まらず答え、答えは入力の 3 倍と頭の書き足しに収まる。
    #[test]
    fn the_answer_is_bounded(url in url(), bits in any::<u32>()) {
        let answer = canonicalize(&url, bits & KNOWN_FLAGS);
        let limit = url.len().saturating_mul(3).saturating_add(16);
        prop_assert!(answer.len() <= limit);
    }

    /// 知られた旗の中で答えを変えない旗 (ICU_BROWSER_MODE と ICU_ESCAPE) は、有っても無くても同じ。
    #[test]
    fn some_flags_change_nothing(url in url(), bits in any::<u32>()) {
        let flags = bits & KNOWN_FLAGS;
        let without = flags & !0x8200_0000;
        prop_assert_eq!(canonicalize(&url, flags), canonicalize(&url, without));
    }
}

/// 呼び出しの引数の番地。
const URL: u32 = 0x100;
/// 入れ物の番地。
const OUT: u32 = 0x1000;
/// 文字の数の番地。
const LENGTH: u32 = 0x3000;

/// 番地 `at` の語。
fn word(memory: &mut BTreeMap<u32, u8>, at: u32) -> u32 {
    Guest::sole(memory).words::<1>(Va::new(at)).map_or(0, |[word]| word)
}

proptest! {
    /// 入れ物が足りれば書き換えた並びとその長さを書き、足りなければ要る数だけを書いて入れ物に触れない。
    #[test]
    fn the_room_decides_what_is_written(path in "[a-z/. ]{0,40}", room in 0_u32..80) {
        let url = format!("http://h/{path}");
        let mut memory: BTreeMap<u32, u8> = (URL..URL + 0x100).chain(LENGTH..LENGTH + 4).map(|at| (at, 0)).collect();
        memory.extend((OUT..OUT + 0x200).map(|at| (at, 0xee)));
        memory.extend((URL..).zip(url.bytes()));
        memory.extend((LENGTH..).zip(room.to_le_bytes()));
        let asked = (Va::new(URL), Va::new(OUT), Va::new(LENGTH), Flags(0));
        let mut wide = memory.clone();
        wide.extend((URL..).zip(url.encode_utf16().flat_map(u16::to_le_bytes)));
        let answer = internet_canonicalize_url_a(Guest::sole(&mut memory), asked);
        prop_assert_eq!(internet_canonicalize_url_w(Guest::sole(&mut wide), asked), answer);
        prop_assert_eq!(word(&mut wide, LENGTH), word(&mut memory, LENGTH));
        let expected = canonicalize(url.as_bytes(), 0);
        let length = sake_num::len32(expected.len()).absent(Absent::OutOfRange, u32::MAX);
        if room == 0 {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
            prop_assert_eq!(word(&mut memory, LENGTH), 0);
        } else if length < room {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::SUCCESS, 1)));
            prop_assert_eq!(word(&mut memory, LENGTH), length);
            let written = Guest::sole(&mut memory).c_string(Va::new(OUT), 100).ok().flatten();
            prop_assert_eq!(written, Some(expected));
        } else {
            prop_assert_eq!(answer, Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
            prop_assert_eq!(word(&mut memory, LENGTH), length.saturating_add(1));
            prop_assert_eq!(memory.get(&OUT), Some(&0xee));
        }
    }
}
