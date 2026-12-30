use proptest::prelude::*;

use sake_winapi::word::Word;

use super::{Layout, field, layout, pointer, Counts, Flags, Function, Pairing, Situation, copy_name, ends_with_separator, into_directory, pairing, wild};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

const QUIET: u16 = 0x10 | 0x200 | 0x400;

#[test]
fn functions_are_one_to_four() {
    assert_eq!([0, 1, 2, 3, 4, 5].map(Function::of), [None, Some(Function::Move), Some(Function::Copy), Some(Function::Delete), Some(Function::Rename), None]);
}

#[test]
fn flags_need_every_quiet_bit() {
    assert!(Flags::of(QUIET).is_some());
    for missing in [0x10, 0x200, 0x400] {
        assert!(Flags::of(QUIET & !missing).is_none());
    }
    assert!(Flags::of(QUIET | 0x1000).is_none());
}

#[test]
fn copy_names_keep_the_extension() {
    for (name, attempt, expected) in [("x.txt", 1, "x - Copy.txt"), ("x.txt", 2, "x - Copy (2).txt"), ("two", 1, "two - Copy"), (".ini", 1, ".ini - Copy"), ("a.b.c", 3, "a.b - Copy (3).c")] {
        assert_eq!(copy_name(&units(name), attempt), units(expected));
    }
}

#[test]
fn wildcards_and_separators() {
    assert!(wild(&units("a*")) && wild(&units("a?")) && !wild(&units("a")));
    assert!(ends_with_separator(&units(r"a\")) && !ends_with_separator(&units("a")) && !ends_with_separator(&[]));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 欄は重ならずに順に並び、番地の欄は 64 ビットでは 8 バイトに揃う。
    /// 番地の欄は、64 ビットで上の半分があれば読めない番地になる。
    #[test]
    fn high_pointers_are_unreadable(low: u32, high: u32) {
        let bytes = [low.to_le_bytes(), high.to_le_bytes()].concat();
        prop_assert_eq!(field(&bytes, 0), low);
        prop_assert_eq!(pointer(&bytes, 0, Word::Narrow), low);
        prop_assert_eq!(pointer(&bytes, 0, Word::Wide), if high == 0 { low } else { u32::MAX });
        prop_assert_eq!(field(&bytes, 8), 0);
    }

    #[test]
    fn layouts_keep_their_order(wide: bool) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let Layout { size, function, from, to, flags, aborted, mappings } = layout(word);
        let ordered = [function, from, to, flags, sake_num::host_len(aborted), sake_num::host_len(mappings)];
        prop_assert!(ordered.is_sorted() && ordered.iter().all(|&at| at < size));
        let alignment = if wide { 8 } else { 4 };
        prop_assert!(from.is_multiple_of(alignment));
        let [aborted_at, mappings_at] = layout(word).written(0x1000);
        prop_assert!(aborted_at < mappings_at);
    }

    #[test]
    fn flags_keep_their_bits(value in any::<u16>()) {
        if let Some(flags) = Flags::of(value) {
            prop_assert_eq!(value & QUIET, QUIET);
            prop_assert_eq!(flags.many_destinations(), value & 1 != 0);
            prop_assert_eq!(flags.rename_on_collision(), value & 8 != 0);
            prop_assert_eq!(flags.files_only(), value & 0x80 != 0);
        }
    }

    #[test]
    fn pairs_need_as_many_destinations_as_sources(value in any::<u16>(), sources in 0usize..5, destinations in 0usize..5) {
        let flags = Flags::of(value | QUIET);
        if let Some(flags) = flags {
            match pairing(flags, Counts { sources, destinations }) {
                Some(Pairing::Single) => prop_assert_eq!(destinations, 1),
                Some(Pairing::Pairs) => prop_assert!(flags.many_destinations() && destinations == sources),
                None => prop_assert_ne!(destinations, 1),
            }
        }
    }

    #[test]
    fn a_new_name_extends_the_old_one(name in prop::collection::vec(prop::sample::select(vec![0x61u16, 0x2E, 0x20]), 1..8), attempt in 1u32..20) {
        let made = copy_name(&name, attempt);
        prop_assert!(made.len() > name.len());
        prop_assert!(made.ends_with(&name[name.iter().rposition(|unit| *unit == 0x2E).filter(|at| *at > 0).unwrap_or(name.len())..]));
        prop_assert_ne!(copy_name(&name, attempt), copy_name(&name, attempt.saturating_add(1)));
    }

    #[test]
    fn any_reason_puts_sources_inside(a: bool, b: bool, c: bool, d: bool) {
        let situation = Situation { destination_is_directory: a, trailing_separator: b, several_sources: c, wildcard: d };
        prop_assert_eq!(into_directory(situation), a || b || c || d);
    }

    /// 型紙の文字と終わりの区切りは、どんな並びの名前でも見つかる。
    #[test]
    fn one_unit_makes_a_name_special(before in "[a-z.\\\\]{0,6}", special in prop::sample::select(vec!["*", "?", "\\", ".", "/"]), after in "[a-z.]{0,3}") {
        let name = units(&format!("{before}{special}{after}"));
        prop_assert_eq!(wild(&name), special == "*" || special == "?");
        let last = if after.is_empty() { special } else { "" };
        prop_assert_eq!(ends_with_separator(&name), last == "\\");
        prop_assert_eq!((wild(&units(&before)), ends_with_separator(&units(&before))), (false, before.ends_with('\\')));
    }
}
