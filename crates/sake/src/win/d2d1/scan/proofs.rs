//! 多角形の縁が掛かる行と点、点の数の足し方、覆う割合の証明。

use super::*;

/// 全ての点の取り方。
fn sampling() -> Sampling {
    if kani::any() {
        Sampling::Smooth
    } else if kani::any() {
        Sampling::Whole
    } else {
        Sampling::Fine
    }
}

/// 四画素の中の全ての縁: 掛かる行は、上の端から下の端の前まで。行の上の縁の位置は、答えの点の左の点より右で、答えの点より右でない。
#[kani::proof]
#[kani::unwind(3)]
fn d2d_edges_cover_rows() {
    let [x, y, across, down]: [u8; 4] = kani::any();
    kani::assume(x < 64 && y < 64 && across < 64 && down < 64);
    let sampling = if kani::any() { Sampling::Smooth } else { Sampling::Whole };
    assert!(Sampling::Fine.samples() == 1 && Sampling::Fine.grid() == 256 && Sampling::Whole.grid() == 16 && Sampling::Whole.fineness() == 4);
    let (from, to) = ([i32::from(x), i32::from(y)], [i32::from(across), i32::from(down)]);
    let scale = if sampling == Sampling::Smooth { 8 } else { 1 };
    let row: i64 = kani::any();
    kani::assume((0..32).contains(&row));
    let covered = |at: u8| i64::from(at) * scale <= row * 16;
    let edge = Edge::new(from, to, sampling);
    let on = edge.is_some_and(|edge| edge.first <= row && row < edge.end);
    assert!(on == (covered(y) != covered(down)));
    if let (true, Some(edge)) = (on, edge) {
        assert!(edge.turn == if down < y { -1 } else { 1 });
        let at = edge.crossing(row);
        let ([left, top], [run, drop]) = (edge.top, edge.run);
        let place = left * drop + (row * 16 - top) * run;
        assert!(place <= at * 16 * drop && (at - 1) * 16 * drop < place);
    }
}

/// 全ての数: 0 は 0、64 からは 255、間は四倍に近い割合で、多いほど小さくならない。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_sample_levels() {
    let count: u32 = kani::any();
    let held = level(count);
    assert!((held == 0) == (count == 0) && (held == 255) == (count >= 64));
    if count < 64 {
        assert!((i64::from(held) * 64 - i64::from(count) * 255).abs() <= 32);
        assert!(held < level(count + 1));
    }
}

/// 三画素の行と全ての範囲: 画素ごとの数は、範囲と行の両方に入る点の重さの和だけ増える。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_rows_count_samples() {
    let (from, to, first): (i8, i8, i8) = (kani::any(), kani::any(), kani::any());
    let samples = if kani::any() { 4 } else { 1 };
    let row = Row { first: i64::from(first), length: 3 * samples, samples, weight: 5 };
    let mut counts = [7; 3];
    row.add((i64::from(from), i64::from(to)), &mut counts);
    for (start, count) in [0, 1, 2].map(|at| i64::from(first) + at * samples).into_iter().zip(counts) {
        let held = (i64::from(to).min(start + samples) - i64::from(from).max(start)).max(0);
        assert!(i64::from(count) == 7 + 5 * held);
    }
    let value: u32 = kani::any();
    assert!(low(i64::from(value)) == value);
}

/// 画素の境目の長方形と画素の真ん中を囲む長方形: 触れうる範囲は長方形の画素で、中の画素は全て覆い、範囲の外は 0。
#[kani::proof]
#[kani::unwind(9)]
fn d2d_masks_fill_squares() {
    let (left, top): (u8, u8) = (kani::any(), kani::any());
    kani::assume(left < 4 && top < 4);
    let [x, y] = [left, top].map(|at| i32::from(at) * 16);
    let square = vec![vec![[x, y], [x + 15, y], [x + 15, y + 15], [x, y + 15]]];
    let sampling = sampling();
    let (across, down) = (u32::from(left), u32::from(top));
    let area = reach(&square, Sampling::Whole).unwrap();
    assert!(area == Area { left: across, top: down, right: across + 1, bottom: down + 1 });
    assert!(reach(&[], sampling).is_none());
    let mask = Mask { area, levels: vec![9] };
    let (at, row): (u32, u32) = (kani::any(), kani::any());
    assert!(mask.level(at, row) == if at == across && row == down { 9 } else { 0 });
}

/// 一画素を囲む長方形は、どちらの塗り方でもその画素を全て覆う。二重に囲めば、巻き数で塗るときだけ覆う。
#[kani::proof]
#[kani::unwind(10)]
fn d2d_masks_count_turns() {
    let square = vec![[0, 0], [16, 0], [16, 16], [0, 16]];
    let area = Area { left: 0, top: 0, right: 1, bottom: 1 };
    let winding = kani::any();
    let twice = Mask::new(&[square.clone(), square], winding, Sampling::Whole, area);
    assert!(twice.level(0, 0) == if winding { 255 } else { 0 });
}
