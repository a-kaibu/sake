use core::cmp::Ordering;

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Flags, LocaleNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LongPtr;

use super::locale::Collator;
use super::*;
use crate::testing::Bytes;

#[derive(Default)]
struct World {
    bytes: Bytes,
    sorting: Sorting,
}

impl Collation for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.bytes)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn thread_lcid(&self) -> Option<u32> {
        None
    }

    fn sorting(&mut self) -> &mut Sorting {
        &mut self.sorting
    }
}

impl crate::ctype::calls::Typing for World {
    fn guest(&mut self) -> Guest<'_> {
        Collation::guest(self)
    }

    fn code_page(&self) -> CodePage {
        Collation::code_page(self)
    }
}

impl World {
    fn put_wide(&mut self, at: u32, text: &str) {
        let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        self.bytes.put(at, &bytes);
    }
}

const FIRST: u32 = 0x1000;
const SECOND: u32 = 0x2000;
const TARGET: u32 = 0x3000;

fn words() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9]{0,6}"
}

proptest! {
    /// 引数を入れ替えると順が逆になり、同じ列は等しい。
    #[test]
    fn order_is_antisymmetric(first in words(), second in words()) {
        let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        let forward = linguistic_order(&units(&first), &units(&second), 0, CodePage::Western).unwrap();
        let back = linguistic_order(&units(&second), &units(&first), 0, CodePage::Western).unwrap();
        prop_assert_eq!(forward, back.reverse());
        prop_assert_eq!(linguistic_order(&units(&first), &units(&first), 0, CodePage::Western), Ok(Ordering::Equal));
    }

    /// `CompareStringW` は順を `CSTR_*` で返し、`lstrcmp` の組は -1・0・1 で返す。最初の一回だけ最後のエラーを 0 にする。
    #[test]
    fn compare_string_w_follows_the_order(first in words(), second in words()) {
        let mut world = World::default();
        world.put_wide(FIRST, &first);
        world.put_wide(SECOND, &second);
        world.bytes.put(FIRST + 0x100, format!("{first}\0").as_bytes());
        world.bytes.put(SECOND + 0x100, format!("{second}\0").as_bytes());
        let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        let order = linguistic_order(&units(&first), &units(&second), 0, CodePage::Western).unwrap();
        let args = (LocaleNumber(0x400), Flags(0), Va::new(FIRST), DataLength(u32::MAX), Va::new(SECOND), DataLength(u32::MAX));
        let answer = compare_string_w(&mut world, args).unwrap();
        prop_assert_eq!(answer.value, cstr(order));
        prop_assert_eq!(answer.error, Some(WinError::SUCCESS));
        prop_assert_eq!(compare_string_w(&mut world, args).unwrap().error, None);
        let narrow = (Va::new(FIRST + 0x100), Va::new(SECOND + 0x100));
        let wide = (Va::new(FIRST), Va::new(SECOND));
        prop_assert_eq!(lstrcmp_w(&mut world, wide).unwrap().value, lstrcmp_a(&mut world, narrow).unwrap().value);
        prop_assert_eq!(lstrcmpi_w(&mut world, wide).unwrap().value, lstrcmpi_a(&mut world, narrow).unwrap().value);
        let answer = compare_string_a(&mut world, (LocaleNumber(0x400), Flags(0), narrow.0, DataLength(u32::MAX), narrow.1, DataLength(u32::MAX))).unwrap();
        prop_assert!((1..=3).contains(&answer.value));
    }

    /// 測った表の番号は一つの並べ方だけを持つ。
    #[test]
    fn every_listed_locale_has_one_collator(lcid in prop_oneof![Just(0x400_u32), Just(0x409), Just(0x411), Just(0x40c), Just(0x7777), Just(0x406), any::<u32>()]) {
        let found = Collator::of(lcid);
        let expected = match lcid {
            0x400 => Some(Collator::Default),
            0x409 => Some(Collator::Invariant),
            0x411 => Some(Collator::Japanese),
            0x40c => Some(Collator::AsciiInvariant),
            0x7777 => Some(Collator::Invalid),
            0x406 => None,
            _ => found,
        };
        prop_assert_eq!(found, expected);
    }

    /// 無い地域の他は、ASCII の列の順を決める。不変の並びは機械のコードページによらない。
    #[test]
    fn ascii_is_ordered_in_every_collator(first in words(), second in words()) {
        let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        let (wide_first, wide_second) = (units(&first), units(&second));
        for collator in [Collator::Default, Collator::Japanese, Collator::Invariant, Collator::AsciiInvariant] {
            for system in [CodePage::Western, CodePage::Japanese] {
                prop_assert!(collator.wide(&wide_first, &wide_second, system).is_some());
                prop_assert!(collator.narrow(first.as_bytes(), second.as_bytes(), system).is_some());
            }
        }
        prop_assert_eq!(Collator::Invariant.wide(&wide_first, &wide_second, CodePage::Japanese), Some(CodePage::Western));
    }

    /// 最初の一回だけが最初。
    #[test]
    fn only_the_first_call_is_first(calls in 1_usize..5) {
        let mut sorting = Sorting::default();
        let seen: Vec<bool> = (0..calls).map(|_| first_compare(&mut sorting)).collect();
        prop_assert_eq!(seen.iter().filter(|first| **first).count(), 1);
        prop_assert!(seen.first().copied().unwrap_or_default());
    }

    /// 並べ替えのキーは丸ごと書き、入らない長さは扱わない。
    #[test]
    fn a_sort_key_is_written_whole(text in words()) {
        let mut world = World::default();
        world.bytes.put(FIRST, format!("{text}\0").as_bytes());
        world.bytes.put(TARGET, &[0xAA; 128]);
        let args = |room| (LocaleNumber(0x400), Flags(0x400), Va::new(FIRST), DataLength(u32::MAX), Va::new(TARGET), DataLength(room));
        prop_assert!(asks_for_key(0x400) && !asks_for_key(0));
        let length = sort_key_of(&mut world, args(128)).unwrap().value;
        prop_assert!(length > 0);
        prop_assert!(sort_key_of(&mut world, args(0)).is_err());
    }

    /// キーを頼めばキーを、写しを頼めば写した列を書く。
    #[test]
    fn a_mapping_picks_the_key_or_the_case(text in "[a-z]{1,8}") {
        let mut world = World::default();
        world.bytes.put(FIRST, format!("{text}\0").as_bytes());
        world.bytes.put(TARGET, &[0xAA; 128]);
        let args = |(locale, flags)| (LocaleNumber(locale), Flags(flags), Va::new(FIRST), DataLength(u32::MAX), Va::new(TARGET), DataLength(128));
        let key = mapping::lc_map_string_a(&mut world, args((0x400, 0x400)));
        prop_assert_eq!(key, sort_key_of(&mut world, args((0x400, 0x400))));
        let upper = mapping::lc_map_string_a(&mut world, args((0x409, 0x200))).unwrap();
        prop_assert_eq!(usize::try_from(upper.value).unwrap(), text.len().saturating_add(1));
        let mut made = vec![0; text.len()];
        Collation::guest(&mut world).read_into(Va::new(TARGET), &mut made).unwrap();
        prop_assert_eq!(made, text.to_ascii_uppercase().into_bytes());
    }
}

proptest! {
    /// 名前が NULL の `CompareStringEx` は既定の地域の `CompareStringW` と同じ順で、ハンドルは受け取らない。
    #[test]
    fn a_null_name_compares_as_the_default_locale(first in words(), second in words()) {
        let mut world = World::default();
        world.put_wide(FIRST, &first);
        world.put_wide(SECOND, &second);
        let wide = compare_string_w(&mut world, (LocaleNumber(0x400), Flags(0), Va::new(FIRST), DataLength(u32::MAX), Va::new(SECOND), DataLength(u32::MAX))).unwrap();
        let ex = |handle| (Va::new(0), Flags(0), Va::new(FIRST), DataLength(u32::MAX), Va::new(SECOND), DataLength(u32::MAX), Va::new(0), Va::new(0), LongPtr(handle));
        prop_assert_eq!(named::compare_string_ex(&mut world, ex(0)).unwrap().value, wide.value);
        prop_assert_eq!(named::compare_string_ex(&mut world, ex(1)).unwrap(), Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
}
