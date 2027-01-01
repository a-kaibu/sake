use proptest::prelude::*;

use super::{Em, Glyph, Positioning, begins_pair, counts, kern_design, kerned, legacy_pairs, scaled, substituted};

/// 数の並びのビッグエンディアンのバイト列。
fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// `indices` の特徴を使う DFLT の用字系と、特徴の一覧 `features` と、置き換えか位置の表の一覧 `lookups` を持つ表。
fn layout(indices: &[u16], features: &[u8], lookups: &[u8]) -> Vec<u8> {
    let count = u16::try_from(indices.len()).expect("少ない");
    let scripts = [words(&[1]), b"DFLT".to_vec(), words(&[8, 4, 0, 0, 0xFFFF, count]), words(indices)].concat();
    let featured = 10_u16.strict_add(u16::try_from(scripts.len()).expect("小さい"));
    let listed = featured.strict_add(u16::try_from(features.len()).expect("小さい"));
    [words(&[1, 0, 10, featured, listed]).as_slice(), &scripts, features, lookups].concat()
}

/// 特徴 `tag` ごとの一つの置き換え `(種類, 部分の表)` を、DFLT の用字系に持つ GSUB の表。
fn substitutions(lookups: &[([u8; 4], u16, &[u16])]) -> Vec<u8> {
    let count = u16::try_from(lookups.len()).expect("少ない");
    let indices: Vec<u16> = (0..count).collect();
    let (mut records, mut features) = (words(&[count]), Vec::new());
    for (index, (tag, _, _)) in indices.iter().zip(lookups) {
        records.extend_from_slice(tag);
        records.extend(words(&[count.strict_mul(6).strict_add(2).strict_add(index.strict_mul(6))]));
        features.extend(words(&[0, 1, *index]));
    }
    let features = [records, features].concat();
    let mut list = Vec::new();
    let mut offsets = Vec::new();
    for (_, kind, part) in lookups {
        offsets.push(count.strict_mul(2).strict_add(2).strict_add(u16::try_from(list.len()).expect("小さい")));
        list.extend(words(&[*kind, 0, 1, 8]));
        list.extend(words(part));
    }
    layout(&indices, &features, &[words(&[count]), words(&offsets), list].concat())
}

/// 組「グリフ 5 の後の 6」の送り幅へ `add` を足す kern の特徴を、DFLT の用字系に持つ GPOS の表。
fn pairs(add: i16) -> Vec<u8> {
    let features = [words(&[1]), b"kern".to_vec(), words(&[8, 0, 1, 0])].concat();
    let lookups = words(&[1, 4, 2, 0, 1, 8, 1, 12, 4, 0, 1, 18, 1, 1, 5, 1, 6, add.cast_unsigned()]);
    layout(&[0], &features, &lookups)
}

/// 詰め幅は組の前のグリフだけに、表の数のとおりに付く。
#[test]
fn pairs_move_only_the_first_glyph() {
    let em = Em { pixels: 2048, units: 2048 };
    for add in [-200, 96] {
        let table = pairs(add);
        let tables = Positioning { gpos: Some(&table), gdef: None, kern: None };
        assert_eq!(kerned(tables, em, &[5, 6, 5, 5, 6]), Some(vec![i32::from(add), 0, 0, i32::from(add), 0]));
        assert_eq!(kerned(tables, em, &[6, 5]), Some(vec![0, 0]));
    }
    assert_eq!(kerned(Positioning { gpos: Some(&[]), gdef: None, kern: None }, em, &[5, 6]), Some(vec![0, 0]));
}

/// 画素の半分は大きい方へ丸める (Windows の正と負の詰め幅)。
#[test]
fn half_a_pixel_rounds_up() {
    let at = |pixels| Em { pixels, units: 2048 };
    assert_eq!(scaled(96, at(32)), Some(2));
    assert_eq!(scaled(96, at(96)), Some(5));
    assert_eq!(scaled(-300, at(256)), Some(-37));
    assert_eq!(scaled(-152, at(2048)), Some(-152));
    assert_eq!(scaled(1, Em { pixels: 1, units: 0 }), None);
}

proptest! {
    /// どの並びでも、詰め幅は「5 の後に 6 が続く所」の 5 だけに付き、数は大きさに合わせた表の数。
    #[test]
    fn only_listed_pairs_move(glyphs in proptest::collection::vec(4_u16..8, 0..12), add in -500_i16..500, pixels in 1_u32..3000) {
        let table = pairs(add);
        let em = Em { pixels, units: 2048 };
        let found = kerned(Positioning { gpos: Some(&table), gdef: None, kern: None }, em, &glyphs);
        let expected: Vec<i32> = (0..glyphs.len()).map(|at| if glyphs.get(at..at.strict_add(2)) == Some(&[5, 6]) { scaled(i32::from(add), em).expect("収まる") } else { 0 }).collect();
        prop_assert_eq!(found, Some(expected));
    }

    /// 大きさに合わせた数は、元の比から半分より離れない。
    #[test]
    fn scaled_is_the_nearest(design in -4000_i32..4000, pixels in 1_u32..3000, units in 16_u16..4096) {
        let found = i64::from(scaled(design, Em { pixels, units }).expect("収まる"));
        let off = found.strict_mul(i64::from(units)).strict_sub(i64::from(design).strict_mul(i64::from(pixels)));
        prop_assert!(off.strict_mul(2).unsigned_abs() <= u64::from(units).strict_add(1));
    }
}

/// グリフと元の文字の数の並び。
fn shown(gsub: &[u8], glyphs: &[u16]) -> Option<Vec<(u16, usize)>> {
    substituted(gsub, None, glyphs).map(|run| run.iter().map(|Glyph { glyph, points }| (*glyph, *points)).collect())
}

/// 書体の表のとおりに、続くグリフは一つに、一つのグリフは続くグリフに替わり、元の文字の数の和は変わらない。
#[test]
fn letters_are_joined_and_split() {
    let ligature = [1, 8, 1, 14, 1, 1, 5, 1, 4, 9, 3, 6, 7];
    let split = [1, 8, 1, 14, 1, 1, 9, 2, 20, 21];
    let table = substitutions(&[(*b"liga", 2, &split), (*b"ccmp", 4, &ligature)]);
    assert_eq!(shown(&table, &[5, 6, 7, 5, 6]), Some(vec![(9, 3), (5, 1), (6, 1)]));
    let ordered = substitutions(&[(*b"ccmp", 4, &ligature), (*b"liga", 2, &split)]);
    assert_eq!(shown(&ordered, &[5, 6, 7, 5, 6]), Some(vec![(20, 3), (21, 0), (5, 1), (6, 1)]));
    let moved = substitutions(&[(*b"liga", 1, &[1, 6, 10, 2, 1, 5, 7, 0])]);
    assert_eq!(shown(&moved, &[4, 5, 7, 8]), Some(vec![(4, 1), (15, 1), (17, 1), (8, 1)]));
    let chosen = substitutions(&[(*b"liga", 1, &[2, 10, 2, 30, 31, 1, 2, 5, 6])]);
    assert_eq!(shown(&chosen, &[6, 5]), Some(vec![(31, 1), (30, 1)]));
    let unwanted = substitutions(&[(*b"calt", 1, &[1, 6, 10, 1, 1, 5])]);
    assert_eq!(shown(&unwanted, &[5]), Some(vec![(5, 1)]));
    assert_eq!(shown(&table, &[]), Some(Vec::new()));
    assert_eq!(shown(&[], &[0, 65535]), Some(vec![(0, 1), (65535, 1)]));
}

proptest! {
    /// どの並びでも、左から順に「5 6 7 を 9 に」まとめてから「9 を 20 21 に」分けたものになり、元の文字の数の和は変わらない。
    #[test]
    fn every_run_is_joined_then_split(glyphs in prop::collection::vec(prop_oneof![4..10u16, any::<u16>()], 0..24), runs in prop::collection::vec(0..24usize, 0..4)) {
        let mut glyphs = glyphs;
        for at in runs {
            let at = at.min(glyphs.len());
            glyphs.splice(at..at, [5, 6, 7]);
        }
        let ligature = [1, 8, 1, 14, 1, 1, 5, 1, 4, 9, 3, 6, 7];
        let split = [1, 8, 1, 14, 1, 1, 9, 2, 20, 21];
        let table = substitutions(&[(*b"ccmp", 4, &ligature), (*b"liga", 2, &split)]);
        let mut expected = Vec::new();
        let mut rest = glyphs.as_slice();
        while let [first, after @ ..] = rest {
            let (glyph, points, left) = if let [5, 6, 7, left @ ..] = rest { (9, 3, left) } else { (*first, 1, after) };
            if glyph == 9 {
                expected.extend([(20, points), (21, 0)]);
            } else {
                expected.push((glyph, points));
            }
            rest = left;
        }
        let run = substituted(&table, None, &glyphs).map(|run| run.iter().map(|Glyph { glyph, points }| (*glyph, *points)).collect::<Vec<_>>());
        prop_assert_eq!(run.as_ref().map(|run| run.iter().map(|(_, points)| points).sum::<usize>()), Some(glyphs.len()));
        prop_assert_eq!(run, Some(expected));
    }
}

/// 同じ位置に続くグリフは、初めの一つが次の位置までの文字を持つ。
#[test]
fn characters_are_counted_by_cluster() {
    assert_eq!(counts(&[0, 0, 3, 4], 6), Some(vec![3, 0, 1, 2]));
    assert_eq!(counts(&[], 0), Some(Vec::new()));
    assert_eq!((counts(&[2, 1], 3), counts(&[4], 3)), (None, None));
}

proptest! {
    /// 組の初めになれるのは、組の調整の範囲に入るグリフ (ここでは 5) だけ。詰め幅の設計の単位の数はその 5 の後が 6 の所にだけ付く。
    #[test]
    fn only_the_first_glyph_of_a_pair_begins_one(glyphs in proptest::collection::vec(4_u16..8, 0..12), add in -500_i16..500) {
        let table = pairs(add);
        let tables = Positioning { gpos: Some(&table), gdef: None, kern: None };
        prop_assert_eq!(begins_pair(tables, &glyphs), Some(glyphs.contains(&5)));
        let expected: Vec<i32> = (0..glyphs.len()).map(|at| if glyphs.get(at..at.strict_add(2)) == Some(&[5, 6]) { i32::from(add) } else { 0 }).collect();
        prop_assert_eq!(kern_design(tables, &glyphs), Some(expected));
    }
}

/// kern の特徴も kern の表も無い書体では、組の初めになれるグリフは無い。
#[test]
fn a_font_without_pairs_begins_none() {
    assert_eq!(begins_pair(Positioning { gpos: None, gdef: None, kern: None }, &[5]), Some(false));
}

/// kern の表の組「グリフ 5 の後の 6」は、前のグリフだけを動かす。横でない部分表は扱わない。
#[test]
fn the_legacy_table_moves_only_its_pairs() {
    let table = |coverage: u16, add: i16| words(&[0, 1, 0, 20, coverage, 1, 6, 0, 0, 5, 6, add.cast_unsigned()]);
    assert_eq!(legacy_pairs(&table(1, -117), &[5, 6, 5, 5, 6]), Some(vec![-117, 0, 0, -117, 0]));
    assert_eq!(legacy_pairs(&table(1, 39), &[]), Some(Vec::new()));
    assert_eq!(legacy_pairs(&table(0, 39), &[5, 6]), None);
}

proptest! {
    /// 詰め幅はグリフと同じ数で、組の左のグリフだけに付く。
    #[test]
    fn the_legacy_pairs_follow_the_glyphs(glyphs in proptest::collection::vec(4_u16..8, 0..12), add in -500_i16..500) {
        let table = words(&[0, 1, 0, 20, 1, 1, 6, 0, 0, 5, 6, add.cast_unsigned()]);
        let expected: Vec<i32> = (0..glyphs.len()).map(|at| if glyphs.get(at..at.strict_add(2)) == Some(&[5, 6]) { i32::from(add) } else { 0 }).collect();
        prop_assert_eq!(legacy_pairs(&table, &glyphs), Some(expected));
    }
}
