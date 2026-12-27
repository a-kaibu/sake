use proptest::prelude::*;

use super::*;

/// 点。
fn point() -> impl Strategy<Value = Point<i64>> {
    (-30i64..30, -30i64..30).prop_map(|(x, y)| Point { x, y })
}

/// 進みの列。
fn pace() -> impl Strategy<Value = Pace> {
    prop_oneof![
        Just(Pace::Natural),
        proptest::collection::vec(-20i32..20, 0..8).prop_map(Pace::Across),
        proptest::collection::vec([-20i32..20, -20i32..20], 0..8).prop_map(Pace::Pairs),
    ]
}

/// 文字の幅の列、文字の間隔、進みの列から決まるペン。
fn pens() -> impl Strategy<Value = Pens> {
    (proptest::collection::vec(1i64..20, 0..6), -5i64..5, pace()).prop_filter_map("短い列", |(widths, extra, pace)| pace.pens(&widths, extra))
}

/// 行の寸法。
fn setting() -> impl Strategy<Value = Setting> {
    (-5i64..20, 0i64..30).prop_map(|(ascent, height)| Setting { ascent, height })
}

fn solid_set(laid: &Laid) -> BTreeSet<(i64, i64)> {
    match &laid.marks {
        Marks::Solid(set) => set.clone(),
        Marks::Blended(_) => BTreeSet::new(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_pens_advance_by_each_width(widths in proptest::collection::vec(1i64..40, 0..8), extra in -50i64..50, pace in pace()) {
        let steps: Option<Vec<(i64, i64)>> = widths.iter().enumerate().map(|(index, &width)| match &pace {
            Pace::Natural => Some((if width.saturating_add(extra) > 0 { width.saturating_add(extra) } else { width }, 0)),
            Pace::Across(list) => list.get(index).map(|step| (i64::from(*step).saturating_add(extra), 0)),
            Pace::Pairs(list) => list.get(index).map(|[across, up]| (i64::from(*across).saturating_add(extra), i64::from(*up))),
        }).collect();
        let got = pace.pens(&widths, extra);
        match steps {
            None => prop_assert_eq!(got, None),
            Some(steps) => {
                let mut pen = Point { x: 0i64, y: 0i64 };
                let mut at = Vec::new();
                for (across, up) in steps {
                    at.push(pen);
                    pen = Point { x: pen.x.saturating_add(across), y: pen.y.saturating_sub(up) };
                }
                prop_assert_eq!(got, Some(Pens { at, end: pen, pairs: matches!(pace, Pace::Pairs(_)) }));
            }
        }
    }

    #[test]
    fn the_span_covers_every_pen(pens in pens(), height in 0i64..40) {
        let span = pens.span(height);
        let rows: Vec<i64> = pens.at().iter().map(|pen| pen.y).collect();
        prop_assert_eq!((span.left, span.right), (0, pens.end.x.saturating_add(i64::from(pens.pairs))));
        prop_assert_eq!((span.top, span.bottom), (rows.iter().copied().min().unwrap_or(0), rows.iter().copied().max().unwrap_or(0).saturating_add(height)));
    }

    #[test]
    fn a_cleartype_row_is_a_pixel_wider(width in -99i64..99, height in -99i64..99) {
        let line = Size { width, height };
        prop_assert_eq!(Marks::Solid(BTreeSet::new()).row(line), Area { left: 0, top: 0, right: width, bottom: height });
        prop_assert_eq!(Marks::Blended(BTreeMap::new()).row(line), Area { left: -1, top: 0, right: width.saturating_add(1), bottom: height });
    }

    #[test]
    fn dots_outside_the_line_are_not_drawn(pens in pens(), setting in setting(), pen in point(), dots in proptest::collection::vec(point(), 0..20)) {
        let mut solid = Solid::new(&pens, setting);
        for dot in &dots {
            solid.lit(pen, *dot);
        }
        let expected: BTreeSet<(i64, i64)> = dots.iter().filter_map(|dot| {
            let down = dot.y.saturating_add(setting.ascent);
            (0..setting.height).contains(&down).then(|| (pen.x.saturating_add(dot.x), pen.y.saturating_add(down)))
        }).collect();
        let laid = solid.finish(&pens);
        prop_assert_eq!(solid_set(&laid), expected);
        prop_assert_eq!((laid.end, laid.height, laid.ascent, laid.back), ((pens.end.x, pens.end.y), setting.height, setting.ascent, pens.span(setting.height)));
    }

    #[test]
    fn raised_dots_count_up_from_the_baseline(pens in pens(), setting in setting(), pen in point(), dots in proptest::collection::vec(point(), 0..20), low in -20i64..5, high in -5i64..20) {
        let mut solid = Solid::new(&pens, setting);
        for dot in &dots {
            solid.raised(pen, *dot, &(low..high));
        }
        let expected: BTreeSet<(i64, i64)> = dots.iter().filter(|dot| dot.y >= low && dot.y < high).map(|dot| {
            (pen.x.saturating_add(dot.x), pen.y.saturating_add(setting.ascent).saturating_sub(dot.y).saturating_sub(1))
        }).collect();
        prop_assert_eq!(solid_set(&solid.finish(&pens)), expected);
    }

    #[test]
    fn a_bitmap_widens_the_back_to_its_ink(pens in pens(), setting in setting(), pen in point(), left in -20i64..20, top in -20i64..20, inked_from in -20i64..20, inked_width in 0i64..20, dots in proptest::collection::vec(point(), 0..20)) {
        let bitmap = Bitmap { left, top, inked_from, inked_width };
        let mut solid = Solid::new(&pens, setting);
        solid.bitmap(pen, bitmap, &dots);
        let expected: BTreeSet<(i64, i64)> = dots.iter().filter_map(|dot| {
            let down = setting.ascent.saturating_sub(top).saturating_add(dot.y);
            (0..setting.height).contains(&down).then(|| (pen.x.saturating_add(left).saturating_add(dot.x), pen.y.saturating_add(down)))
        }).collect();
        let laid = solid.finish(&pens);
        prop_assert_eq!(solid_set(&laid), expected);
        let inked = pen.x.saturating_add(inked_from);
        let span = pens.span(setting.height);
        let pairs = i64::from(pens.pairs);
        let right = pens.end.x.max(inked.saturating_add(inked_width)).saturating_add(pairs);
        prop_assert_eq!(laid.back, Area { left: inked.min(0), right, ..span });
    }

    #[test]
    fn overlapping_images_fold_their_levels(pens in pens(), setting in setting(), images in proptest::collection::vec((point(), -9i64..0, 0i64..9, proptest::collection::vec((point(), [0u8..7, 0u8..7, 0u8..7]), 0..8)), 0..5)) {
        let mut blend = Blend::new(&pens, setting);
        let mut expected: BTreeMap<(i64, i64), Levels> = BTreeMap::new();
        let (mut left, mut right) = (-1i64, pens.end.x.saturating_add(1));
        for (pen, from, to, lit) in &images {
            let drawn: Vec<((i64, i64), Levels)> = lit.iter().map(|(dot, levels)| ((dot.x, dot.y), *levels)).collect();
            blend.image(*pen, *from..*to, &drawn);
            for (dot, levels) in lit {
                let down = dot.y.saturating_add(setting.ascent);
                if (0..setting.height).contains(&down) {
                    let at = (pen.x.saturating_add(dot.x), pen.y.saturating_add(down));
                    let before = expected.get(&at).copied().unwrap_or_default();
                    let mut sum = [0u8; 3];
                    for (sum, (before, level)) in sum.iter_mut().zip(before.into_iter().zip(*levels)) {
                        *sum = before.saturating_add(level).min(6);
                    }
                    expected.insert(at, cleartype::folded(sum));
                }
            }
            left = left.min(pen.x.saturating_add(*from));
            right = right.max(pen.x.saturating_add(*to));
        }
        let span = pens.span(setting.height);
        let back = if images.is_empty() { Area { left: 0, top: 0, right: 0, bottom: 0 } } else { Area { left, top: span.top, right: right.saturating_add(i64::from(pens.pairs)), bottom: span.bottom } };
        let laid = blend.finish(&pens);
        prop_assert_eq!((laid.back, laid.marks), (back, Marks::Blended(expected)));
    }
}
