//! 走査線の演算のオラクル試験。参照実装は遅くてもよく、本実装とは
//! 独立に全ての辺・全ての帯を調べる。

use proptest::prelude::*;
use super::*;
use crate::geom::Size;

fn area() -> impl Strategy<Value = Area> {
    (-8i64..8, -8i64..8, 1i64..6, 1i64..6).prop_map(|(left, top, width, height)| Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

fn mode() -> impl Strategy<Value = Mode> {
    prop_oneof![Just(Mode::And), Just(Mode::Or), Just(Mode::Xor), Just(Mode::Diff), Just(Mode::Copy)]
}

fn input_point(rects: &[Area], x: i64, y: i64) -> bool {
    rects.iter().any(|rect| rect.contains(Point { x, y }))
}

fn assert_normal(region: &Region) {
    let mut key = (i64::MIN, i64::MIN);
    for (index, area) in region.areas().iter().enumerate() {
        assert!(area.right > area.left && area.bottom > area.top, "空の矩形 {area:?}");
        let now = (area.top, area.left);
        assert!(key <= now, "正規の並びでない: {key:?} の後に {now:?}");
        key = now;
        for earlier in region.areas().iter().take(index) {
            assert!(earlier.intersect(*area).is_empty(), "矩形が重なる: {earlier:?} と {area:?}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 192, ..ProptestConfig::default() })]

    /// 走査線の組み合わせは、小さい範囲の全ての点で入力の矩形の集合演算と同じ。
    /// 結果の矩形は空でなく、正規の順で、互いに重ならない。
    #[test]
    fn scanline_combination_matches_point_sets(a in prop::collection::vec(area(), 0..8), b in prop::collection::vec(area(), 0..8), mode in mode()) {
        let combined = combine_scanline(&a, &b, mode);
        assert_normal(&combined);
        for y in -13i64..13 {
            for x in -13i64..13 {
                let (pa, pb) = (input_point(&a, x, y), input_point(&b, x, y));
                let want = match mode {
                    Mode::And => pa && pb,
                    Mode::Or => pa || pb,
                    Mode::Xor => pa != pb,
                    Mode::Diff => pa && !pb,
                    Mode::Copy => pa,
                };
                prop_assert_eq!(combined.contains(Point { x, y }), want, "point ({}, {}) mode {:?}", x, y, mode);
            }
        }
    }

    /// 領域は足した矩形の点の和で、矩形は互いに重ならない。重なり・囲む矩形・平行移動・引き算も
    /// 点の集合のとおり。
    #[test]
    fn regions_hold_exactly_their_points(parts in prop::collection::vec(any::<[i8; 4]>(), 0..5), cut: [i8; 4], (dx, dy) in (-20i64..20, -20i64..20)) {
        let area = |[l, t, w, h]: [i8; 4]| Area::at(Point { x: i64::from(l / 4), y: i64::from(t / 4) }, Size { width: i64::from(w.unsigned_abs() / 8), height: i64::from(h.unsigned_abs() / 8) });
        let areas: Vec<Area> = parts.iter().map(|part| area(*part)).collect();
        let cut = area(cut);
        let mut region = Region::rect(Area::at(Point { x: 0, y: 0 }, Size { width: 0, height: 0 }));
        prop_assert!(region.is_empty() && region.bounds().is_none());
        for each in &areas {
            region.add(*each);
        }
        let other = Region::rect(cut);
        let pieces = cut.subtract(areas.first().copied().unwrap_or(cut));
        prop_assert!(pieces.len() <= 4);
        let mut any = false;
        let (mut low_x, mut low_y, mut high_x, mut high_y) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
        let intersection = region.intersect(cut);
        let common = region.intersect_region(&other);
        let mut removed = region.clone();
        removed.remove(cut);
        prop_assert_eq!(&region.without(cut), &removed);
        let shifted = region.offset(Point { x: dx, y: dy });
        let shifted_cut = cut.shift(Point { x: dx, y: dy });
        for y in -40i64..60 {
            for x in -40i64..60 {
                let inside = areas.iter().any(|each| each.contains(Point { x, y }));
                prop_assert_eq!(region.contains(Point { x, y }), inside);
                let holding = region.areas().iter().filter(|each| each.contains(Point { x, y })).count();
                prop_assert!(holding <= 1);
                prop_assert_eq!(intersection.contains(Point { x, y }), inside && cut.contains(Point { x, y }));
                prop_assert_eq!(removed.areas().iter().filter(|each| each.contains(Point { x, y })).count(), usize::from(inside && !cut.contains(Point { x, y })));
                prop_assert_eq!(common.contains(Point { x, y }), inside && cut.contains(Point { x, y }));
                let (tx, ty) = (x.wrapping_add(dx), y.wrapping_add(dy));
                prop_assert_eq!(shifted_cut.contains(Point { x: tx, y: ty }), cut.contains(Point { x, y }));
                prop_assert_eq!(shifted.contains(Point { x: tx, y: ty }), inside);
                let first = areas.first().copied().unwrap_or(cut);
                prop_assert_eq!(pieces.iter().filter(|piece| piece.contains(Point { x, y })).count(), usize::from(cut.contains(Point { x, y }) && !first.contains(Point { x, y })));
                if inside {
                    any = true;
                    (low_x, low_y, high_x, high_y) = (low_x.min(x), low_y.min(y), high_x.max(x), high_y.max(y));
                }
            }
        }
        prop_assert_eq!(region.is_empty(), !any);
        let bounds = region.bounds();
        prop_assert_eq!(bounds.map(|b| (b.left, b.top, b.right, b.bottom)), any.then(|| (low_x, low_y, high_x.wrapping_add(1), high_y.wrapping_add(1))));
        prop_assert_eq!(Region::rect(cut).is_empty(), cut.is_empty());
    }

    /// 矩形の照会は、辺も含めた矩形 (幅や高さが 0 の線と点も) が、どれかの矩形の内側 (辺を除く) に入れば真。座標を 2 倍して、画素の間の点も調べる。
    #[test]
    fn a_queried_rectangle_reaches_inside_a_part(parts in prop::collection::vec(area(), 0..4), (left, top) in (-9i64..14, -9i64..14), (width, height) in (0i64..4, 0i64..4)) {
        let mut region = Region::default();
        for part in &parts {
            region.add(*part);
        }
        let rect = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let within = |from: i64, to: i64, low: i64, high: i64| (from << 1..=to << 1).any(|at| low << 1 < at && at < high << 1);
        let wanted = region.areas().iter().any(|part| within(rect.left, rect.right, part.left, part.right) && within(rect.top, rect.bottom, part.top, part.bottom));
        prop_assert_eq!(region.overlaps_rect(rect), wanted);
        if !rect.is_empty() {
            prop_assert_eq!(region.overlaps_rect(rect), !region.intersect(rect).is_empty());
        }
    }

    /// 矩形の重なりは、両方に含まれる点の集合と同じ。
    #[test]
    fn intersection_is_the_common_points(a in any::<[i8; 4]>(), b in any::<[i8; 4]>(), x: i8, y: i8) {
        let area = |[l, t, w, h]: [i8; 4]| Area::at(Point { x: i64::from(l), y: i64::from(t) }, Size { width: i64::from(w.unsigned_abs()), height: i64::from(h.unsigned_abs()) });
        let (first, second) = (area(a), area(b));
        let (x, y) = (i64::from(x), i64::from(y));
        prop_assert_eq!(first.intersect(second).contains(Point { x, y }), first.contains(Point { x, y }) && second.contains(Point { x, y }));
        let (cx, cy) = (first.left.max(second.left), first.top.max(second.top));
        prop_assert_eq!(first.intersect(second).is_empty(), !(first.contains(Point { x: cx, y: cy }) && second.contains(Point { x: cx, y: cy })));
    }

    /// 行の区間から作る領域は、行を一つずつの矩形の和にしたものと同じ正規の形。
    #[test]
    fn rows_become_the_normal_form(rows in prop::collection::btree_map(-9i64..9, prop::collection::vec((-8i64..8, 1i64..5), 1..4), 0..9), dy in -5i64..5) {
        let rows: Rows = rows.into_iter().map(|(y, spans)| (y, sake_geom::bands::joined(spans.into_iter().map(|(left, width)| (left, left.wrapping_add(width))).collect()))).collect();
        let single: Vec<Area> = rows.iter().flat_map(|(y, spans)| spans.iter().map(move |&(left, right)| Area { left, top: *y, right, bottom: y.wrapping_add(1) })).collect();
        let region = Region::of_rows(&rows);
        prop_assert_eq!(&region, &combine_scanline(&single, &[], Mode::Or));
        // 下端だけを延ばした囲む矩形は、ずらしても付いてきて、演算をすると消える。
        let low = Held::reaching(region.clone(), 20);
        prop_assert_eq!(low.points(), &region);
        prop_assert_eq!(low.offset(Point { x: 0, y: dy }).bounds(), region.bounds().map(|bounds| Area { top: bounds.top.wrapping_add(dy), bottom: dy.wrapping_add(20), ..bounds }));
        prop_assert_eq!(Held::from(combine_scanline(low.points().areas(), &[], Mode::Or)).bounds(), region.bounds());
    }
}

/// kikizake GDI.RGN.COMBINE / COPY。2×2 の全ての部分集合対と 5 モード。
#[test]
fn exhaustive_region_boolean_algebra() {
    let cells = [(0i64, 0i64), (1, 0), (0, 1), (1, 1)];
    let rects = |mask: u8| cells.iter().enumerate().filter_map(|(bit, &(left, top))| {
        (mask & (1 << bit) != 0).then_some(Area {
            left, top, right: left.saturating_add(1), bottom: top.saturating_add(1),
        })
    }).collect::<Vec<_>>();
    for a in 0u8..16 {
        for b in 0u8..16 {
            for (mode, want) in [(Mode::And, a & b), (Mode::Or, a | b), (Mode::Xor, a ^ b), (Mode::Diff, a & !b), (Mode::Copy, a)] {
                let region = combine_scanline(&rects(a), &rects(b), mode);
                assert_normal(&region);
                for (i, &(x, y)) in cells.iter().enumerate() {
                    assert_eq!(region.contains(Point { x, y }), want & (1 << i) != 0, "{a} {mode:?} {b}");
                }
            }
        }
    }
}
