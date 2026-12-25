//! 表の選び方を、値から組み立てたファイルと、行を総当たりする遅いモデルで比べる。

use proptest::prelude::*;

use super::{PAGE, choose};
use crate::Refusal;

const X86_64: u32 = 0x0100_0007;
const ARM64: u32 = 0x0100_000C;

/// 表の一行の元の値。
#[derive(Clone, Copy, Debug)]
struct Entry {
    kind: u32,
    subtype: u32,
    at: u32,
    size: u32,
}

/// 表と、`length` バイトまでの 0 を持つファイル。
fn file(entries: &[Entry], length: usize) -> Vec<u8> {
    let mut file = 0xCAFE_BABE_u32.to_be_bytes().to_vec();
    file.extend_from_slice(&u32::try_from(entries.len()).unwrap().to_be_bytes());
    for entry in entries {
        for value in [entry.kind, entry.subtype, entry.at, entry.size, 0] {
            file.extend_from_slice(&value.to_be_bytes());
        }
    }
    file.resize(file.len().max(length), 0);
    file
}

/// 行の持つバイトの位置。
fn bytes(entry: &Entry) -> std::ops::Range<u64> {
    u64::from(entry.at)..u64::from(entry.at).saturating_add(u64::from(entry.size))
}

/// 前の行 `first` と後の行 `second` が両立しないか (XNU の `fatfile_validate_fatarches`)。空の行は、他の行の中にあるか、
/// 始まりが同じ前の行が空でなければ、重なる。
fn clash(first: &Entry, second: &Entry) -> bool {
    let (one, two) = (bytes(first), bytes(second));
    // (大きさは 32 ビットの端もあるので、一つずつは数えない)
    let shared = !one.is_empty() && !two.is_empty() && one.start.max(two.start) < one.end.min(two.end);
    let empty_second = two.is_empty() && one.contains(&two.start);
    let empty_first = one.is_empty() && two.contains(&one.start) && two.start < one.start;
    (first.kind, first.subtype) == (second.kind, second.subtype) || shared || empty_second || empty_first
}

/// この CPU の行の点。
fn grade(entry: &Entry) -> u32 {
    match (entry.kind, entry.subtype & 0x00FF_FFFF) {
        (X86_64, 8) => 2,
        (X86_64, 3) => 1,
        _ => 0,
    }
}

/// 選ぶ行の始まりと大きさ。
fn model(entries: &[Entry], length: usize) -> Result<(u64, u64), Refusal> {
    let table = entries.len().saturating_mul(20).saturating_add(8);
    let (table, length) = (u64::try_from(table).unwrap(), u64::try_from(length.max(table)).unwrap());
    let outside = entries.iter().any(|entry| bytes(entry).start < table || bytes(entry).end > u64::from(u32::MAX) || bytes(entry).end > length);
    let clashes = entries.iter().enumerate().any(|(index, first)| entries.iter().skip(index.saturating_add(1)).any(|second| clash(first, second)));
    if outside || clashes {
        return Err(Refusal::BadTable);
    }
    let best = [2, 1].into_iter().find_map(|wanted| entries.iter().find(|entry| grade(entry) == wanted));
    best.map(|entry| (u64::from(entry.at), u64::from(entry.size))).ok_or(Refusal::OtherProcessor)
}

fn chosen(file: &[u8]) -> Result<(u64, u64), Refusal> {
    choose(file).map(|slice| (slice.at, slice.size))
}

/// 表の終わりの近く (重なりやすい) と、端の値。
fn entry() -> impl Strategy<Value = Entry> {
    let kind = prop_oneof![4 => Just(X86_64), 1 => Just(ARM64), 1 => any::<u32>()];
    let subtype = prop_oneof![Just(3_u32), Just(8), Just(0x8000_0003), Just(0x8000_0008), Just(0), any::<u32>()];
    let at = prop_oneof![8 => 48_u32..80, 2 => 40_u32..140, 1 => 0_u32..40, 1 => Just(u32::MAX - 1), 1 => any::<u32>()];
    let size = prop_oneof![8 => 0_u32..6, 2 => 0_u32..30, 1 => Just(u32::MAX), 1 => any::<u32>()];
    (kind, subtype, at, size).prop_map(|(kind, subtype, at, size)| Entry { kind, subtype, at, size })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_table_is_chosen_from_as_the_model_does(entries in prop::collection::vec(entry(), 0..4), length in prop_oneof![50_usize..90, 90_usize..200]) {
        prop_assert_eq!(chosen(&file(&entries, length)), model(&entries, length));
    }

    /// 表の無いファイルは、それ自身が一つのプログラム。
    #[test]
    fn a_file_without_a_table_is_one_program(file in prop::collection::vec(any::<u8>(), 0..64)) {
        prop_assume!(!file.starts_with(&0xCAFE_BABE_u32.to_be_bytes()));
        let slice = choose(&file).unwrap();
        prop_assert!(slice.at == 0 && slice.size == u64::try_from(file.len()).unwrap() && slice.told.is_none());
    }

    /// どんな表でも止まらず、選んだ行はファイルの中にある。
    #[test]
    fn a_broken_table_never_points_outside(tail in prop::collection::vec(any::<u8>(), 0..120)) {
        let mut file = 0xCAFE_BABE_u32.to_be_bytes().to_vec();
        file.extend_from_slice(&tail);
        if let Ok(slice) = choose(&file) {
            prop_assert!(slice.at.saturating_add(slice.size) <= u64::try_from(file.len()).unwrap());
        }
    }
}

#[test]
fn a_table_must_fit_the_first_page() {
    let entry = |number: u32| Entry { kind: X86_64, subtype: number.saturating_mul(256).saturating_add(3), at: 8192_u32.saturating_add(number), size: 1 };
    let most = usize::try_from((PAGE - 8) / 20).unwrap();
    for (count, fits) in [(most, true), (most.saturating_add(1), false)] {
        let entries: Vec<Entry> = (0..u32::try_from(count).unwrap()).map(entry).collect();
        assert_eq!(choose(&file(&entries, 9000)).is_ok(), fits, "{count} 行");
    }
}

/// 同じ始まりの空の行は、前の行が空でないときだけ重なる。
#[test]
fn an_empty_row_at_the_same_start_depends_on_the_order() {
    let empty = Entry { kind: X86_64, subtype: 3, at: 48, size: 0 };
    let full = Entry { kind: X86_64, subtype: 8, at: 48, size: 4 };
    assert_eq!(chosen(&file(&[empty, full], 60)), Ok((48, 4)));
    assert_eq!(chosen(&file(&[full, empty], 60)), Err(Refusal::BadTable));
}

/// 接する二行はどちらの順でも重ならず、ファイルの終わりちょうどまでは中にある。
#[test]
fn touching_rows_and_the_end_of_the_file_are_inside() {
    let first = Entry { kind: X86_64, subtype: 3, at: 48, size: 4 };
    let second = Entry { kind: X86_64, subtype: 8, at: 52, size: 4 };
    for rows in [[first, second], [second, first]] {
        assert_eq!(chosen(&file(&rows, 56)), Ok((52, 4)));
        assert_eq!(chosen(&file(&rows, 55)), Err(Refusal::BadTable));
    }
    // 一バイトでも分け合えば、どちらの順でも重なる
    let longer = Entry { size: 5, ..first };
    for rows in [[longer, second], [second, longer]] {
        assert_eq!(chosen(&file(&rows, 60)), Err(Refusal::BadTable));
    }
}
