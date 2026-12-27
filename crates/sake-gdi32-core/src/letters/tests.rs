use proptest::prelude::*;

use super::*;

/// 画素の行の濃さ。
fn painted(on: bool) -> Depth {
    if on { Depth::Whole } else { Depth::Of16(0) }
}

/// 灯る標本の行と列を持つ小さい走査の結果。
fn raster() -> impl Strategy<Value = Raster> {
    let row = proptest::collection::btree_set(-20i64..20, 0..10);
    proptest::collection::vec(row, 1..6).prop_map(|rows| {
        let lit = (-2i64..).zip(&rows).map(|(at, columns)| (at, columns.iter().copied().collect())).collect();
        Raster { columns: -20..20, rows: -2..len64(rows.len()).cast_signed().saturating_sub(2), lit }
    })
}

/// 行の並びの中の、行 `row`・列 `column` の濃さ。
fn seen(rows: &[Row], row: i64, column: i64) -> Option<Depth> {
    let line = rows.iter().find(|line| line.row == row)?;
    line.depths.get(usize::try_from(column.checked_sub(line.left)?).ok()?).copied()
}

/// 走査の結果の灯る標本の (下向きの行, 列)。
fn lights(raster: &Raster) -> Vec<(i64, i64)> {
    raster.lit.iter().flat_map(|(row, columns)| columns.iter().map(|column| (under(*row), *column))).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_bold_row_is_the_union_with_the_shifted_one(lit in proptest::collection::vec(any::<bool>(), 0..40), left in -9i64..9) {
        let row = Row { row: 3, left, depths: lit.iter().map(|on| painted(*on)).collect() };
        let struck = row.struck();
        prop_assert_eq!((struck.row, struck.left, struck.depths.len()), (3, left, lit.len().saturating_add(1)));
        for (at, depth) in struck.depths.iter().enumerate() {
            let here = lit.get(at).is_some_and(|on| *on);
            let before = at.checked_sub(1).and_then(|at| lit.get(at)).is_some_and(|on| *on);
            prop_assert_eq!(*depth, painted(here || before));
        }
    }

    #[test]
    fn a_row_ends_after_its_pixels(row in -99i64..99, left in -99i64..99, width in 0usize..40, right in -99i64..99, down in -99i64..99) {
        let line = Row { row, left, depths: vec![Depth::Whole; width] };
        prop_assert_eq!(line.right(), left.saturating_add(i64::try_from(width).unwrap_or(0)));
        let moved = line.moved(Point { x: right, y: down });
        prop_assert_eq!((moved.row, moved.left, moved.depths), (row.saturating_add(down), left.saturating_add(right), line.depths));
        prop_assert_eq!(Row::dot(Point { x: right, y: down }), Row { row: down, left: right, depths: vec![Depth::Whole] });
    }

    #[test]
    fn a_plate_lays_every_row_on_one_box(rows in proptest::collection::vec((-4i64..4, -6i64..6, proptest::collection::vec(0u8..17, 1..6)), 1..6)) {
        let rows: Vec<Row> = rows.into_iter().map(|(row, left, counts)| Row { row, left, depths: counts.into_iter().map(Depth::Of16).collect() }).collect();
        let joined = plate(&rows).unwrap_or_default();
        let columns = rows.iter().map(|line| line.left).min().zip(rows.iter().map(Row::right).max());
        let lines = rows.iter().map(|line| line.row).min().zip(rows.iter().map(|line| line.row).max());
        let ((left, right), (top, bottom)) = (columns.unwrap_or_default(), lines.unwrap_or_default());
        prop_assert_eq!(joined.iter().map(|line| line.row).collect::<Vec<_>>(), (top..=bottom).collect::<Vec<_>>());
        for line in &joined {
            prop_assert_eq!((line.left, line.right()), (left, right));
            for (column, depth) in (left..).zip(&line.depths) {
                let most = rows.iter().filter_map(|one| seen(std::slice::from_ref(one), line.row, column)).fold(Depth::Of16(0), Depth::over);
                prop_assert_eq!(*depth, most);
            }
        }
    }

    #[test]
    fn a_bold_raster_is_the_union_with_the_shifted_one(before in raster()) {
        prop_assert_eq!(before.clone().emboldened(false), before.clone());
        let bold = before.clone().emboldened(true);
        prop_assert_eq!((bold.columns.clone(), bold.rows.clone()), (before.columns.start..before.columns.end.saturating_add(1), before.rows.clone()));
        for ((row, columns), (bold_row, bold_columns)) in before.lit.iter().zip(&bold.lit) {
            let both: std::collections::BTreeSet<i64> = columns.iter().flat_map(|column| [*column, column.saturating_add(1)]).collect();
            prop_assert_eq!((bold_row, bold_columns), (row, &both.into_iter().collect::<Vec<_>>()));
        }
    }

    #[test]
    fn one_sample_a_pixel_paints_every_lit_sample(source in raster()) {
        let rows = source.whole_rows().unwrap_or_default();
        let lights = lights(&source);
        for row in downward(&source.rows) {
            for column in source.columns.clone() {
                prop_assert_eq!(seen(&rows, row, column), Some(painted(lights.contains(&(row, column)))));
            }
        }
        prop_assert_eq!(len64(rows.len()), len64(source.lit.len()));
    }

    #[test]
    fn sixteen_samples_are_counted_in_their_pixels(source in raster(), x in -9i64..9, y in -9i64..9) {
        let rows = source.sixteenths(Point { x, y }).unwrap_or_default();
        let side = 4;
        let lights: Vec<(i64, i64)> = lights(&source).into_iter().map(|(row, column)| (row.saturating_add(y).div_euclid(side), column.saturating_add(x).div_euclid(side))).collect();
        let mut total = 0usize;
        for line in &rows {
            for (column, depth) in (line.left..).zip(&line.depths) {
                let count = lights.iter().filter(|at| **at == (line.row, column)).count();
                total = total.saturating_add(count);
                prop_assert_eq!(*depth, Depth::Of16(u8::try_from(count).unwrap_or(u8::MAX)));
            }
        }
        prop_assert_eq!(total, lights.len());
    }

    #[test]
    fn three_colors_count_shifted_windows(source in raster(), right in -9i64..9) {
        let rows = source.colored_rows(right).unwrap_or_default();
        let lights: Vec<(i64, i64)> = lights(&source).into_iter().map(|(row, column)| (row, column.saturating_add(right))).collect();
        // 画素 p の、色ごとの窓は標本 [6p + shift, 6p + 6 + shift) 。赤は 2 左、青は 2 右。
        for line in &rows {
            for (pixel, depth) in (line.left..).zip(&line.depths) {
                let start = pixel.saturating_mul(6);
                let count = |shift: i64| {
                    let from = start.saturating_add(shift);
                    let window = from..from.saturating_add(6);
                    u8::try_from(lights.iter().filter(|(row, at)| *row == line.row && window.contains(at)).count()).unwrap_or(u8::MAX)
                };
                prop_assert_eq!(*depth, Depth::Each([count(-2), count(0), count(2)]));
            }
        }
        for (row, at) in &lights {
            for back in [LEAN, 0, LEAN.saturating_neg()] {
                prop_assert!(seen(&rows, *row, at.saturating_add(back).div_euclid(6)).is_some());
            }
        }
    }

    #[test]
    fn a_pixel_range_is_the_narrowest_cover(start in -999i64..999, length in 0i64..99, samples in 1i64..9) {
        let end = start.saturating_add(length);
        let got = pixels(&(start..end), samples);
        prop_assert!(got.start.saturating_mul(samples) <= start && got.start.saturating_add(1).saturating_mul(samples) > start);
        prop_assert!(got.end.saturating_mul(samples) >= end && got.end.saturating_sub(1).saturating_mul(samples) < end);
    }

    #[test]
    fn a_leaned_point_moves_by_its_height(x in -100_000i64..100_000, y in -100_000i64..100_000) {
        let moved = leaned(Point { x, y });
        prop_assert_eq!(moved.y, y);
        // 動かす長さは y の 0x5700 / 65536 倍の、半画素 (1/64 の半分) 以内。
        let off = moved.x.saturating_sub(x).saturating_mul(0x1_0000).saturating_sub(y.saturating_mul(0x5700));
        prop_assert!(off > -0x8000 && off <= 0x8000, "{off}");
    }

    #[test]
    fn an_advance_rounds_to_the_nearest_part(units in any::<u16>(), ppem in 1u32..600, upm in 1u16..4097, parts in prop_oneof![Just(1i64), Just(POINT), 2i64..20]) {
        let got = Advance { units, ppem, upm }.parts(parts);
        // 正確な値 units × ppem × parts / upm との差は半分以内 (半分は大きい方)。
        let off = got.saturating_mul(i64::from(upm)).saturating_sub(i64::from(units).saturating_mul(i64::from(ppem)).saturating_mul(parts)).saturating_mul(2);
        prop_assert!(off > i64::from(upm).saturating_neg() && off <= i64::from(upm), "{off}");
    }

    #[test]
    fn a_colored_advance_rounds_up_from_thirty(units in any::<u16>(), ppem in 1u32..600, upm in 1u16..4097) {
        let size = Advance { units, ppem, upm };
        let (fine, got) = (size.parts(POINT), size.colored());
        // 画素の 30/64 以上の端数は上へ、それより下は下へ。
        prop_assert_eq!(got, fine.div_euclid(POINT).saturating_add(i64::from(fine.rem_euclid(POINT) >= 30)));
    }

    #[test]
    fn a_bitmap_dot_is_placed_from_its_corner(left in any::<i8>(), top in any::<i8>(), x in any::<u8>(), y in any::<u8>()) {
        let at = placed(Corner { left, top }, Point { x, y });
        prop_assert_eq!(at, Point { x: i64::from(left).saturating_add(i64::from(x)), y: i64::from(y).saturating_sub(i64::from(top)) });
    }

    #[test]
    fn a_column_is_sixty_four_parts(column in -9999i64..9999, units in any::<i16>(), ppem in 0u32..9999) {
        prop_assert_eq!(in_points(column), column.saturating_mul(64));
        let size = Advance { units: 0, ppem, upm: 1 };
        prop_assert_eq!(scaled(units, size), i64::from(units).saturating_mul(i64::from(ppem)).saturating_mul(64));
    }
}

#[test]
fn a_box_holds_every_pixel() {
    let blank = Depth::Of16(0);
    let mut grid = Grid::filled(&(-1..2), &(3..5), blank);
    let painted = grid.as_mut().and_then(|grid| grid.at(4, 1));
    if let Some(cell) = painted {
        *cell = Depth::Whole;
    }
    for (row, column) in [(2, 0), (5, 0), (3, -2), (3, 2)] {
        assert_eq!(grid.as_mut().and_then(|grid| grid.at(row, column).copied()), None);
    }
    assert_eq!(grid.map(Grid::rows), Some(vec![Row { row: 3, left: -1, depths: vec![blank; 3] }, Row { row: 4, left: -1, depths: vec![blank, blank, Depth::Whole] }]));
    let empty = Range { start: 2, end: 1 };
    assert_eq!(Grid::filled(&empty, &(0..1), blank), None);
}

#[test]
fn overlapping_letters_share_a_plate() {
    let row = |row: i64, left: i64, depths: &[Depth]| Row { row, left, depths: depths.to_vec() };
    let blank = Depth::Of16(0);
    assert_eq!(plate(&[]), Some(Vec::new()));
    // 濃さは多い方で、離れた字の間も箱に入る。
    let joined = plate(&[row(0, 0, &[Depth::Of16(3), Depth::Of16(9)]), row(1, 1, &[Depth::Of16(5), Depth::Whole])]);
    assert_eq!(joined, Some(vec![row(0, 0, &[Depth::Of16(3), Depth::Of16(9), blank]), row(1, 0, &[blank, Depth::Of16(5), Depth::Whole])]));
    // 三色 (guest/gdipink.golden の前に測った、足した組と Windows の組)。
    for (sum, shown) in [([0, 0, 4], [0, 1, 3]), ([0, 2, 6], [1, 3, 5]), ([6, 2, 0], [5, 3, 1]), ([6, 4, 1], [6, 4, 2]), ([3, 3, 6], [3, 3, 5]), ([2, 4, 6], [2, 4, 6])] {
        let halves = sum.map(|level: u8| level.div_ceil(2));
        let rest = sum.map(|level: u8| level / 2);
        assert_eq!(plate(&[row(0, 0, &[Depth::Each(halves)]), row(0, 0, &[Depth::Each(rest)])]), Some(vec![row(0, 0, &[Depth::Each(shown)])]), "{sum:?}");
    }
    assert_eq!(Depth::Each([4, 5, 6]).over(Depth::Each([6, 6, 6])), Depth::Each([6; 3]));
}
