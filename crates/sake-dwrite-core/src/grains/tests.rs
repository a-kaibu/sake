//! 文字のまとまりの試験。期待する値は Windows 実機 (guest/dwlines.golden・dwcluster.golden) の出力から写した。

use proptest::prelude::*;

use super::grains;
use super::super::units::character;
use super::super::wrap::Role;

/// guest/dwlines.golden の pair・combined・crlf の、まとまりの長さと印。
#[test]
fn grains_join_marks_to_their_base() {
    let shown = |text: &[u16]| grains(text, &[]).iter().map(|grain| (grain.length, grain.role, grain.wraps, grain.points.len())).collect::<Vec<_>>();
    let pair = [(1, Role::Plain, true, 1), (2, Role::Plain, true, 1), (1, Role::Plain, false, 1), (1, Role::Space, true, 1), (1, Role::Plain, false, 1), (1, Role::Space, false, 1), (1, Role::Plain, true, 1)];
    assert_eq!(shown(&[0x61, 0xD842, 0xDF9F, 0x62, 0x3000, 0x3042, 0xA0, 0x63]), pair);
    let combined = [(2, Role::Plain, true, 2), (2, Role::Plain, false, 2), (1, Role::Plain, true, 1), (2, Role::Plain, false, 2), (1, Role::Plain, true, 1), (1, Role::Plain, false, 1), (1, Role::Plain, true, 1)];
    assert_eq!(shown(&[0x304B, 0x3099, 0x65, 0x301, 0x200B, 0x78, 0x200D, 0x79, 0xFF76, 0xFF9E]), combined);
    let ended = [(1, Role::Plain, false, 1), (1, Role::Return, false, 1), (1, Role::Newline, true, 1), (1, Role::Tab, false, 1), (1, Role::SoftHyphen, false, 1), (1, Role::Newline, true, 1)];
    assert_eq!(shown(&[0x61, 0x0D, 0x0A, 0x09, 0xAD, 0x0D]), ended);
    assert_eq!(shown(&[]), []);
    // ゼロ幅非接合子は前の文字と分かれる。
    assert_eq!(grains(&[0x61, 0x200C, 0x62], &[]).len(), 3);
    let split: Vec<_> = grains(&[0x61, 0x591, 0x301, 0x62], &[0, 1, 3]).iter().map(|grain| (grain.length, grain.wraps)).collect();
    assert_eq!(split, [(1, false), (2, false), (1, true)]);
}

/// 結合する記号は、前の用字系と違えば別のまとまりになり、段落に用字系の決まる文字が在るかはまとまりの全てに付く。
#[test]
fn a_paragraph_settles_its_script() {
    let shown = |text: &[u16]| grains(text, &[]).iter().map(|grain| (grain.length, grain.settled)).collect::<Vec<_>>();
    assert_eq!(shown(&[0x61, 0x483, 0x301]), [(1, true), (2, true)]);
    assert_eq!(shown(&[0x31, 0x483, 0x430, 0x484]), [(2, true), (2, true)]);
    assert_eq!(shown(&[0x31, 0x301, 0x0D, 0x0A, 0x31, 0x61]), [(2, false), (1, false), (1, false), (1, true), (1, true)]);
}

/// 文字の混ざった単位の並び: 字・結合する記号・代用対の半分・改行・空白・キリル・ハングル。
fn units() -> impl Strategy<Value = Vec<u16>> {
    prop::collection::vec(prop_oneof![prop::sample::select(vec![0x61u16, 0x20, 0x0D, 0x0A, 0x301, 0x483, 0x3099, 0x200D, 0xD842, 0xDF9F, 0x1100, 0x1161, 0x09, 0xAD]), any::<u16>()], 0..16)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// まとまりは文字の並びを順に分け、書体の替わる位置の文字は、新しいまとまりを始める。
    #[test]
    fn grains_split_the_text_in_order(text in units(), parts in prop::collection::btree_set(1usize..16, 0..4)) {
        let parts: Vec<usize> = parts.into_iter().collect();
        let made = grains(&text, &parts);
        let mut expected = Vec::new();
        let mut rest = &text[..];
        while let Some((point, width)) = character(rest) {
            expected.push(point);
            rest = &rest[width..];
        }
        let points: Vec<u32> = made.iter().flat_map(|grain| grain.points.iter().copied()).collect();
        prop_assert_eq!(points, expected);
        let mut at = 0_usize;
        for grain in &made {
            let end = at.saturating_add(usize::from(grain.length));
            prop_assert!(!grain.points.is_empty());
            // 二つ目からの文字の始まりに、書体の替わる位置は無い。
            let mut within = at;
            for point in grain.points.iter().take(grain.points.len().saturating_sub(1)) {
                within = within.saturating_add(char::from_u32(*point).map_or(1, char::len_utf16));
                prop_assert!(!parts.contains(&within), "{:?} {:?}", text, parts);
            }
            at = end;
        }
        prop_assert_eq!(at, text.len());
        prop_assert!(made.iter().filter(|grain| grain.role == Role::Return).all(|grain| grain.points == [0x0D]));
    }
}
