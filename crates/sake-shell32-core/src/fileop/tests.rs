use proptest::prelude::*;

use sake_winapi::word::Word;

use super::layout::{Layout, Renamed, field, layout, mapping_block, mapping_size, pointer};
use super::pairing::{Lists, Pairing, Situation, into_directory, split_leaf};
use super::{Flags, Function, Question, blocked, collision_attempt, copy_name, ends_with_separator, numbered_name, wild};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn functions_are_one_to_four() {
    assert_eq!([0, 1, 2, 3, 4, 5].map(Function::of), [None, Some(Function::Move), Some(Function::Copy), Some(Function::Delete), Some(Function::Rename), None]);
}

#[test]
fn only_confirmed_operations_are_silent() {
    for (value, question, silent) in [
        (0x10, Question::Delete, true),
        (0x4010, Question::Delete, false),
        (0x4050, Question::Delete, true),
        (0x10, Question::Overwrite, true),
        (0x610 & !0x10, Question::Overwrite, false),
        (0x200, Question::MakeDirectory, true),
        (0x410, Question::MakeDirectory, false),
        (0x400, Question::Failure, true),
        (0x210, Question::Failure, false),
    ] {
        assert_eq!(Flags::of(value).silent_about(question), silent, "{value:#x} {question:?}");
    }
}

#[test]
fn numbered_names_and_blocking_files() {
    assert_eq!(numbered_name(&units("b.txt"), 1), units("b (2).txt"));
    assert_eq!(numbered_name(&units("d"), 2), units("d (3)"));
    assert_eq!([true, false].map(blocked), [0x7C, 0x03]);
}

#[test]
fn leaves_are_split_at_the_last_separator() {
    for (name, parent, leaf) in [(r"a\b\c", r"a\b", "c"), ("c", "", "c"), (r"a\", "a", "")] {
        assert_eq!(split_leaf(&units(name)), (units(parent).as_slice(), units(leaf).as_slice()));
    }
}

#[test]
fn a_mapping_block_holds_addresses_and_names() {
    let renamed = [Renamed { old: units("a"), new: units("bc") }];
    for (word, header, entry) in [(Word::Narrow, 8u32, 16u32), (Word::Wide, 16, 24)] {
        let block = mapping_block(word, 0x1000, &renamed);
        assert_eq!(block.len(), sake_num::host_len(mapping_size(word, &renamed)));
        assert_eq!(field(&block, 0), 1);
        let entries = field(&block, sake_num::host_len(header / 2));
        assert_eq!(entries, 0x1000 + header);
        let at = sake_num::host_len(header);
        let step = sake_num::host_len((entry - 8) / 2);
        assert_eq!([field(&block, at), field(&block, at + step)], [0x1000 + header + entry, 0x1000 + header + entry + 4]);
        assert_eq!([field(&block, at + 2 * step), field(&block, at + 2 * step + 4)], [1, 2]);
    }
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
        let flags = Flags::of(value);
        prop_assert_eq!(flags.many_destinations(), value & 1 != 0);
        prop_assert_eq!(flags.rename_on_collision(), value & 8 != 0);
        prop_assert_eq!(flags.want_mappings(), value & 0x20 != 0);
        prop_assert_eq!(flags.files_only(), value & 0x80 != 0);
    }

    #[test]
    fn pairs_need_as_many_destinations_as_sources(value in any::<u16>(), sources in 0usize..5, destinations in 0usize..5, wildcard: bool) {
        let flags = Flags::of(value);
        let name = if wildcard { units("a*") } else { units("a") };
        let (from, to) = (vec![name; sources], vec![units("b"); destinations]);
        match (Lists { from: &from, to: &to }).pairing(flags) {
            Pairing::Single => prop_assert!(!flags.many_destinations()),
            Pairing::Pairs => prop_assert!(flags.many_destinations() && destinations == sources && !wildcard),
            Pairing::Zip => prop_assert!(flags.many_destinations() && (destinations < 2 || destinations != sources || wildcard)),
        }
    }

    #[test]
    fn numbered_names_grow_with_the_attempt(name in prop::collection::vec(prop::sample::select(vec![0x61u16, 0x2E]), 1..8), attempt in 1u32..50) {
        let made = numbered_name(&name, attempt);
        prop_assert!(made.len() > name.len());
        prop_assert_ne!(numbered_name(&name, attempt), numbered_name(&name, attempt.saturating_add(1)));
    }

    #[test]
    fn only_a_file_in_the_last_place_is_invalid(itself: bool) {
        prop_assert_eq!(blocked(itself) == 0x7C, itself);
    }

    #[test]
    fn errors_are_silent_only_with_the_flag(value in any::<u16>()) {
        let flags = Flags::of(value);
        prop_assert_eq!(flags.silent_about(Question::Failure), value & 0x400 != 0);
        prop_assert_eq!(flags.silent_about(Question::Overwrite), value & 0x10 != 0);
        prop_assert_eq!(flags.silent_about(Question::MakeDirectory), value & 0x200 != 0);
        prop_assert_eq!(flags.silent_about(Question::Delete), value & 0x10 != 0 && (value & 0x4000 == 0 || value & 0x40 != 0));
    }

    /// 分けた二つを `\\` で繋ぐと元に戻る (`\\` が無ければ全体が後の側)。
    #[test]
    fn a_split_name_joins_back(name in "[a-z\\\\]{0,8}") {
        let name = units(&name);
        let (parent, last) = split_leaf(&name);
        prop_assert!(!last.contains(&0x5C));
        let joined = if name.contains(&0x5C) { [parent, &[0x5C], last].concat() } else { last.to_vec() };
        prop_assert_eq!(joined, name);
    }

    #[test]
    fn a_mapping_block_fills_its_size(wide: bool, names in prop::collection::vec(("[a-z]{0,5}", "[a-z]{0,5}"), 0..4)) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let renamed: Vec<Renamed> = names.iter().map(|(old, new)| Renamed { old: units(old), new: units(new) }).collect();
        let block = mapping_block(word, 0x2000, &renamed);
        prop_assert_eq!(block.len(), sake_num::host_len(mapping_size(word, &renamed)));
        prop_assert_eq!(sake_num::host_len(field(&block, 0)), renamed.len());
    }

    #[test]
    fn a_second_rename_skips_two(attempt in 1u32..50, again: bool) {
        let number = collision_attempt(attempt, again);
        prop_assert_eq!(number == 2, attempt == 2 && !again);
        prop_assert!(number < collision_attempt(attempt.saturating_add(1), again));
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
