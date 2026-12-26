//! 文字の番号と位置の対応の試験。

use proptest::prelude::*;

use super::{Line, Stops};

/// 前から読んでも後ろから読んでも、文字の境目の位置の文字はその文字で、位置は並びの端で止まる。
#[test]
fn every_place_is_answered_by_its_cluster() {
    let forward = Line::new(&[0, 1, 1, 3], &[5, 7, 4, 6], false, Stops::Every).expect("並び");
    assert_eq!((-2..6).map(|at| forward.place(at, false).expect("位置")).collect::<Vec<_>>(), [0, 0, 0, 5, 10, 16, 22, 22]);
    assert_eq!((-2..6).map(|at| forward.place(at, true).expect("位置")).collect::<Vec<_>>(), [0, 0, 5, 10, 16, 22, 22, 22]);
    assert_eq!([-1, 0, 2, 3, 5, 10, 11, 16, 21, 22].map(|x| forward.char_at(x).expect("文字")), [(-1, 1), (0, 0), (0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (3, 0), (3, 1), (4, 0)]);
    let backward = Line::new(&[3, 2, 2, 0], &[6, 4, 7, 5], true, Stops::Every).expect("並び");
    assert_eq!((-2..6).map(|at| backward.place(at, false).expect("位置")).collect::<Vec<_>>(), [22, 22, 22, 17, 11, 6, 0, 0]);
    assert_eq!([-1, 0, 6, 17, 22, 23].map(|x| backward.char_at(x).expect("文字")), [(4, 0), (4, 0), (3, 0), (1, 0), (0, 0), (-1, 1)]);
    let whole = Line::new(&[0, 1, 1, 3], &[5, 7, 4, 6], false, Stops::Ends).expect("並び");
    assert_eq!((0..4).map(|at| [false, true].map(|trailing| whole.place(at, trailing).expect("位置"))).collect::<Vec<_>>(), [[0, 5], [5, 16], [5, 16], [16, 22]]);
    assert_eq!([0, 2, 3, 5, 10, 11, 18, 19, 20].map(|x| whole.char_at(x).expect("文字")), [(0, 0), (0, 0), (0, 1), (1, 0), (1, 0), (1, 2), (3, 0), (3, 0), (3, 1)]);
    let back = Line::new(&[1, 0, 0], &[4, 6], true, Stops::Ends).expect("並び");
    assert_eq!([0, 2, 3, 4, 7, 8].map(|x| back.char_at(x).expect("文字")), [(1, 2), (1, 2), (1, 0), (1, 0), (0, 1), (0, 0)]);
    let folded = Line::new(&[0, 1, 2], &[2, -3, 6], false, Stops::Every).expect("並び");
    assert_eq!([1, 4].map(|x| folded.char_at(x).expect("文字")), [(0, 1), (2, 1)]);
    assert_eq!(forward.total(), 22);
    assert!(forward.covers(0) && forward.covers(21) && forward.covers(22) && !forward.covers(23) && !forward.covers(-1));
    assert_eq!(Line::new(&[1, 0], &[4, 4], false, Stops::Every), None);
    assert_eq!(Line::new(&[0, 2], &[4, 4], false, Stops::Every), None);
    assert_eq!(Line::new(&[0], &[-4], false, Stops::Every).map(|line| line.total), Some(-4));
    assert_eq!(Line::new(&[0, 0], &[0], true, Stops::Every).map(|line| line.char_at(0)), Some(Some((0, 0))));
    assert_eq!(Line::new(&[0], &[], false, Stops::Every), None);
}

/// 文字の順の塊: 塊ごとの文字の数と、グリフの進み (画面の文字の順)。
fn clusters() -> impl Strategy<Value = Vec<(usize, Vec<i32>)>> {
    proptest::collection::vec((1usize..5, proptest::collection::vec(prop_oneof![0i32..12, 0i32..1000], 1..4)), 1..6)
}

/// 塊から、文字ごとの塊の先頭のグリフと、左からの進みを組む。
fn built(parts: &[(usize, Vec<i32>)], backward: bool) -> (Vec<u16>, Vec<i32>) {
    let glyphs: usize = parts.iter().map(|part| part.1.len()).sum();
    let mut firsts = Vec::new();
    let mut steps = Vec::new();
    let mut at = 0usize;
    for (chars, advances) in parts {
        let glyph = if backward { glyphs.strict_sub(1).strict_sub(at) } else { at };
        firsts.extend(std::iter::repeat_n(u16::try_from(glyph).expect("少ないグリフ"), *chars));
        steps.extend(advances);
        at = at.strict_add(advances.len());
    }
    if backward {
        steps.reverse();
    }
    (firsts, steps)
}

/// 文字 `at` の塊の、(塊の始まり、幅、文字の数、塊の中の番号)。並びの向きに測る。`at` は文字の範囲の中。
fn found(parts: &[(usize, Vec<i32>)], at: usize) -> (i64, i64, i64, i64) {
    let (mut first, mut start) = (0usize, 0i64);
    for (chars, advances) in parts {
        let width: i64 = advances.iter().map(|step| i64::from(*step)).sum();
        if at < first.strict_add(*chars) {
            return (start, width, i64::try_from(*chars).expect("少ない文字"), i64::try_from(at.strict_sub(first)).expect("少ない文字"));
        }
        first = first.strict_add(*chars);
        start = start.strict_add(width);
    }
    (start, 0, 1, 0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 境目の位置は、塊の幅を文字の数で等分した分数の床で、右から左なら全体の幅から引いた側に測る。
    #[test]
    fn edges_are_the_floored_fractions(parts in clusters(), backward: bool, trailing: bool) {
        let (firsts, steps) = built(&parts, backward);
        let line = Line::new(&firsts, &steps, backward, Stops::Every).expect("組んだ並び");
        let total: i64 = steps.iter().map(|step| i64::from(*step)).sum();
        for at in 0..firsts.len() {
            let (start, width, chars, part) = found(&parts, at);
            let part = part.strict_add(i64::from(trailing));
            let expected = if backward {
                total.strict_sub(start).strict_sub(width).strict_add(width.strict_mul(chars.strict_sub(part)).div_euclid(chars))
            } else {
                start.strict_add(width.strict_mul(part).div_euclid(chars))
            };
            prop_assert_eq!(line.place(i32::try_from(at).expect("少ない文字"), trailing).map(i64::from), Some(expected));
        }
    }

    /// 位置の文字は、並びの向きに測った距離を含む塊の中で、幅を文字の数で等分した区間の文字で、後ろの半分なら 1。
    #[test]
    fn a_place_is_in_the_half_that_holds_it(parts in clusters(), backward: bool, pick: u32) {
        let (firsts, steps) = built(&parts, backward);
        let line = Line::new(&firsts, &steps, backward, Stops::Every).expect("組んだ並び");
        let total: i64 = steps.iter().map(|step| i64::from(*step)).sum();
        let along = i64::from(pick).rem_euclid(total.strict_add(1));
        if along == total {
            return Ok(());
        }
        let x = i32::try_from(if backward { total.strict_sub(along) } else { along }).expect("小さい幅");
        let (at, half) = line.char_at(x).expect("収まる");
        let (start, width, chars, part) = found(&parts, usize::try_from(at).expect("塊の中"));
        // 塊の最初の文字に、塊の中の番号を戻して比べる。
        let inside = along.strict_sub(start).strict_mul(chars).strict_mul(2);
        let low = part.strict_mul(2).strict_add(i64::from(half)).strict_mul(width);
        prop_assert!(low <= inside && inside < low.strict_add(width), "{inside} {low} {width}");
    }

    /// 左から右の並びの位置は、負の進みで戻っていても、どれかの塊の始まりから終わりの前までか、並びの終わり。
    #[test]
    fn a_covered_place_is_in_a_cluster(parts in clusters(), back in proptest::collection::vec(any::<bool>(), 6), x in -40i32..200) {
        let mut parts = parts;
        for (part, back) in parts.iter_mut().zip(back) {
            if back {
                part.1.iter_mut().for_each(|step| *step = step.strict_neg());
            }
        }
        let (firsts, steps) = built(&parts, false);
        let line = Line::new(&firsts, &steps, false, Stops::Every).expect("組んだ並び");
        let mut edges = vec![0i32];
        for (_, advances) in &parts {
            edges.push(advances.iter().fold(*edges.last().expect("始まり"), |at, step| at.strict_add(*step)));
        }
        let total = line.total();
        prop_assert_eq!(edges.last(), Some(&total));
        for x in edges.iter().copied().chain([x]) {
            let inside = edges.iter().zip(edges.iter().skip(1)).any(|(from, to)| (*from..*to).contains(&x));
            prop_assert_eq!(line.covers(x), inside || x == total, "{}", x);
        }
    }
}
