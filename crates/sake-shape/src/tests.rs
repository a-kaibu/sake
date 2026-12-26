use proptest::prelude::*;

use super::{Glyph, counts, substituted};

/// 数の並びのビッグエンディアンのバイト列。
fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// 特徴 `tag` ごとの一つの置き換え `(種類, 部分の表)` を、DFLT の用字系に持つ GSUB の表。
fn substitutions(lookups: &[([u8; 4], u16, &[u16])]) -> Vec<u8> {
    let count = u16::try_from(lookups.len()).expect("少ない");
    let indices: Vec<u16> = (0..count).collect();
    let scripts = [words(&[1]), b"DFLT".to_vec(), words(&[8, 4, 0, 0, 0xFFFF, count]), words(&indices)].concat();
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
    let featured = 10_u16.strict_add(u16::try_from(scripts.len()).expect("小さい"));
    let listed = featured.strict_add(u16::try_from(features.len()).expect("小さい"));
    [words(&[1, 0, 10, featured, listed]), scripts, features, words(&[count]), words(&offsets), list].concat()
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
