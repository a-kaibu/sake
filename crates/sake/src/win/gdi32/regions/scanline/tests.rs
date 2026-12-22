//! 走査線の演算のオラクル試験。参照実装は遅くてもよく、本実装とは
//! 独立に全ての辺・全ての帯を調べる。

    use proptest::prelude::*;
    use super::*;
    use super::polygon::clamp64;
    use crate::win::division::ceil_div;

    fn area() -> impl Strategy<Value = Area> {
        (-8i64..8, -8i64..8, 1i64..6, 1i64..6).prop_map(|(left, top, width, height)| Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
    }

    fn mode() -> impl Strategy<Value = Mode> {
        prop_oneof![Just(Mode::And), Just(Mode::Or), Just(Mode::Xor), Just(Mode::Diff), Just(Mode::Copy)]
    }

    fn input_point(rects: &[Area], x: i64, y: i64) -> bool {
        rects.iter().any(|rect| rect.contains(x, y))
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

    fn rows_cover(rows: &[Area], x: i64, y: i64) -> bool {
        rows.iter().any(|row| row.contains(x, y))
    }

    /// オラクルの交差 (本実装とは独立に向きも持つ)。
    struct Crossing {
        num: i128,
        den: i128,
        updown: i64,
    }

    /// 交差を対にする (塗りの形で) — 厳密な有理数の順で組むオラクル。
    fn pair_crossings(crossings: &[Crossing], winding: bool) -> Vec<(&Crossing, &Crossing)> {
        let mut spans = Vec::new();
        if winding {
            let mut depth: i64 = 0;
            let mut start: Option<&Crossing> = None;
            for c in crossings {
                let was = depth;
                depth = depth.saturating_add(c.updown);
                if was == 0 && depth != 0 {
                    start = Some(c);
                } else if was != 0 && depth == 0 && let Some(lo) = start.take() {
                    spans.push((lo, c));
                }
            }
        } else {
            let mut iter = crossings.iter();
            while let (Some(lo), Some(hi)) = (iter.next(), iter.next()) {
                spans.push((lo, hi));
            }
        }
        spans
    }

    /// 元の全辺走査による交差。小さい座標では i128 の正確な算術と元の i64 の算術は同じ。
    fn naive_crossings_at(verts: &[(i64, i64)], y: i64) -> Vec<Crossing> {
        let mut crossings = Vec::new();
        let n = verts.len();
        for i in 0..n {
            let next = if i.saturating_add(1) == n { 0 } else { i.saturating_add(1) };
            let (Some(&(x1, y1)), Some(&(x2, y2))) = (verts.get(i), verts.get(next)) else { continue };
            if y1 == y2 || y < y1.min(y2) || y >= y1.max(y2) {
                continue;
            }
            let dy = y2.saturating_sub(y1);
            let mut num = i128::from(x1).saturating_mul(i128::from(dy)).saturating_add(i128::from(y.saturating_sub(y1)).saturating_mul(i128::from(x2.saturating_sub(x1))));
            let mut den = i128::from(dy);
            if dy < 0 {
                num = num.saturating_neg();
                den = den.saturating_neg();
            }
            crossings.push(Crossing { num, den, updown: if y2 > y1 { 1 } else { -1 } });
        }
        crossings.sort_by(|a, b| a.num.saturating_mul(b.den).cmp(&b.num.saturating_mul(a.den)));
        crossings
    }

    /// Active Edge Table を使わない参照実装。行の矩形は縦に繋げない。
    fn naive_polygon_rows(verts: &[(i64, i64)], winding: bool) -> Vec<Area> {
        let mut out = Vec::new();
        let ymin = verts.iter().map(|v| v.1).min().unwrap_or(0);
        let ymax = verts.iter().map(|v| v.1).max().unwrap_or(0);
        let mut y = ymin;
        while y <= ymax {
            let crossings = naive_crossings_at(verts, y);
            for (lo, hi) in pair_crossings(&crossings, winding) {
                // 実機の規則: 両端 ceil で、左は含み右は含まない (kikizake region-32 の poly 群)。
                let left = clamp64(ceil_div(lo.num, lo.den));
                let right = clamp64(ceil_div(hi.num, hi.den));
                if right > left {
                    out.push(Area { left, top: y, right, bottom: y.saturating_add(1) });
                }
            }
            y = y.saturating_add(1);
        }
        out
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
                    prop_assert_eq!(combined.contains(x, y), want, "point ({}, {}) mode {:?}", x, y, mode);
                }
            }
        }

        /// Active Edge Table の行は、全辺を毎行調べる参照実装と同じ点を覆う。
        #[test]
        fn polygon_rows_match_scanline_crossings(verts in prop::collection::vec((-8i64..8, -8i64..8), 3..9), winding: bool) {
            let fast = polygon_rows(&verts, winding);
            let normalized = combine_scanline(&fast, &[], Mode::Or);
            prop_assert_eq!(fast.as_slice(), normalized.areas());
            let naive = naive_polygon_rows(&verts, winding);
            for y in -10i64..10 {
                for x in -12i64..12 {
                    prop_assert_eq!(rows_cover(&fast, x, y), rows_cover(&naive, x, y), "point ({}, {}) winding {} verts {:?}", x, y, winding, verts);
                }
            }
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
                        assert_eq!(region.contains(x, y), want & (1 << i) != 0, "{a} {mode:?} {b}");
                    }
                }
            }
        }
    }
