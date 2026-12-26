//! 矩形のグリフの大きさ・計測・走査変換の性質。

use super::{Abc, Asked, Boxes, Columns, Contours, Face, Reach, Scale, Windows};
use proptest::prelude::*;
use sake_ordered::BTreeSet;

/// セル (上がりと下がりの和) が `ascent + descent` の OS/2 のあるフォント。
fn face(upm: u16, ascent: u16, descent: u16) -> Face {
    Face { upm, head_box: (0, 0, 500, 500), line: (800, -200, 0), windows: Some(Windows { win_ascent: ascent, win_descent: descent, average: 0 }) }
}

fn upright(height: i32) -> Asked {
    Asked { height, bold: false, italic: false }
}

/// 1 単位が 1 画素になる大きさ。
fn unit(bold: bool) -> Scale {
    Scale::new(face(1000, 800, 200), Asked { height: -1000, bold, italic: false }).unwrap()
}

/// 時計回りに角を回る矩形の輪郭。
fn rectangle(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<(i16, i16)> {
    vec![(x0, y0), (x0, y1), (x1, y1), (x1, y0)]
}

fn corners() -> impl Strategy<Value = (i16, i16, i16, i16)> {
    (0i16..40, 0i16..40, 1i16..12, 1i16..12).prop_map(|(x, y, w, h)| (x, y, x.saturating_add(w), y.saturating_add(h)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 負の高さは em の、正の高さはセルの大きさ。
    #[test]
    fn a_negative_height_asks_for_the_em_and_a_positive_one_for_the_cell(height in 1i32..500, ascent in 1u16..3000, descent in 0u16..3000, upm in 16u16..4096) {
        let em = Scale::new(face(upm, ascent, descent), upright(height.checked_neg().unwrap())).unwrap();
        prop_assert_eq!(em.ppem(), i64::from(height));
        let cell = Scale::new(face(upm, ascent, descent), upright(height)).unwrap();
        let sum = i64::from(ascent).checked_add(i64::from(descent)).unwrap();
        let twice = i64::from(height).checked_mul(i64::from(upm)).and_then(|size| size.checked_mul(2)).and_then(|size| size.checked_add(sum)).unwrap();
        prop_assert_eq!(cell.ppem(), twice.checked_div(sum.checked_mul(2).unwrap()).unwrap());
        prop_assert!(!cell.bold() && !cell.italic());
    }

    /// 高さは上がりと下がりの和で、描く行は下がりから上がりまで。
    #[test]
    fn the_height_is_the_ascent_and_descent(height in -500i32..500, weight in any::<u32>()) {
        let scale = Scale::new(face(1000, 800, 200), upright(height)).unwrap();
        let [total, ascent, descent, _, _, _, _, told, italic] = scale.metrics(weight).unwrap();
        prop_assert_eq!(total, ascent.checked_add(descent).unwrap());
        prop_assert_eq!(scale.clip_rows(), (descent.checked_neg().unwrap(), ascent));
        prop_assert_eq!((told, italic), (i64::from(weight), 0));
    }

    /// 太字の合成は、幅 0 でない文字だけを 1 広げる。
    #[test]
    fn bold_widens_every_advance_but_the_empty_one(advance in any::<u16>()) {
        let plain = unit(false).width(advance).unwrap();
        prop_assert_eq!(plain, i64::from(advance));
        prop_assert_eq!(unit(true).width(advance).unwrap(), plain.checked_add(i64::from(advance > 0)).unwrap());
    }

    /// 斜体でない輪郭の横の範囲は、境界の矩形を 1/64 画素にしたもの。上がりと下がりの外は範囲が無い。
    #[test]
    fn an_upright_reach_is_the_scaled_bounds(x0 in -500i16..500, x1 in -500i16..500, y0 in -2000i16..2000, tall in 0i16..500) {
        let y1 = y0.saturating_add(tall);
        let points = [rectangle(x0, y0, x1, y1)];
        let reach = unit(false).reach(Contours { bounds: (x0, y0, x1, y1), points: &points }).unwrap();
        let outside = y1 < -200 || y0 > 800;
        let expected = (!outside).then(|| Reach { low: i64::from(x0).checked_mul(64).unwrap(), high: i64::from(x1).checked_mul(64).unwrap() });
        prop_assert_eq!(reach, expected);
    }

    /// 3 つの値の和は進みで、太字の黒い部分は 1 広い。
    #[test]
    fn the_three_widths_add_up_to_the_advance(width in -1000i64..1000, left in -1000i64..1000, black in 1i64..1000, bold in any::<bool>()) {
        let columns = Columns { left, right: left.checked_add(black).unwrap() };
        let Abc { a, b, c } = unit(bold).abc(width, columns).unwrap();
        prop_assert_eq!(a.checked_add(b).and_then(|sum| sum.checked_add(c)), Some(width));
        prop_assert_eq!((a, b), (left, black.checked_add(i64::from(bold)).unwrap()));
    }

    /// 1 単位が 1 画素の矩形は、中に画素の真ん中がある画素を灯す。
    #[test]
    fn an_upright_box_lights_the_pixels_whose_centres_it_holds((x0, y0, x1, y1) in corners()) {
        let boxes = Boxes::new(&[rectangle(x0, y0, x1, y1)]).unwrap();
        let lit: BTreeSet<(i64, i64)> = unit(false).pixels(&boxes).unwrap().into_iter().collect();
        let expected: BTreeSet<(i64, i64)> = (x0..x1).flat_map(|i| (y0..y1).map(move |j| (i64::from(i), i64::from(j)))).collect();
        prop_assert_eq!(lit, expected);
    }

    /// ビットマップの立っているビットは灯る画素の数で、黒い箱は画素を囲む。
    #[test]
    fn the_bitmap_holds_one_bit_for_each_lit_pixel(all in proptest::collection::vec(corners(), 1..4), bold in any::<bool>()) {
        let contours: Vec<Vec<(i16, i16)>> = all.iter().map(|&(x0, y0, x1, y1)| rectangle(x0, y0, x1, y1)).collect();
        let boxes = Boxes::new(&contours).unwrap();
        let scale = unit(bold);
        let lit = scale.pixels(&boxes).unwrap();
        let bitmap = scale.bitmap(&boxes).unwrap();
        let ones = bitmap.bits.iter().fold(0u32, |sum, byte| sum.saturating_add(byte.count_ones()));
        prop_assert_eq!(usize::try_from(ones).unwrap(), lit.len());
        let columns: BTreeSet<i64> = lit.iter().map(|&(i, _)| i).collect();
        prop_assert_eq!(bitmap.left, *columns.first().unwrap());
        prop_assert_eq!(bitmap.width, columns.last().unwrap().checked_sub(bitmap.left).and_then(|span| span.checked_add(1)).unwrap());
    }

    /// 時計回りの矩形の輪郭だけが矩形の列になる。
    #[test]
    fn only_clockwise_rectangles_are_boxes((x0, y0, x1, y1) in corners()) {
        let good = rectangle(x0, y0, x1, y1);
        prop_assert!(Boxes::new(std::slice::from_ref(&good)).is_some());
        let turned: Vec<(i16, i16)> = good.iter().rev().copied().collect();
        prop_assert!(Boxes::new(&[turned]).is_none());
        prop_assert!(Boxes::new(&[good.iter().take(3).copied().collect()]).is_none());
    }
}

/// グリフの無い文字は、黒い箱 1x1 でビットマップ無し。
#[test]
fn an_empty_glyph_has_a_one_pixel_black_box() {
    let bitmap = unit(false).bitmap(&Boxes::new(&[]).unwrap()).unwrap();
    assert_eq!((bitmap.width, bitmap.rows, bitmap.left, bitmap.top, bitmap.bits.len()), (1, 1, 0, 0, 0));
}
