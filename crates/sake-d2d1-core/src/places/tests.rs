//! 番地・長さ・長方形の計算の性質。広い整数や素直な式と比べる。

use proptest::prelude::{any, prop_assert_eq, proptest};
use sake_vector::real::Real;

use super::{Bearing, Cell, First, Halves, Line, Opacity, Pen, Pitch, Pixels, Placed, Table, extent, in_bytes, pair_words, per_dip, right_to_left, word_at, word_bytes};

fn low(wide: u64) -> u32 {
    u32::try_from(wide & u64::from(u32::MAX)).unwrap_or_default()
}

fn reals<const N: usize>(values: [i16; N]) -> [Real; N] {
    values.map(|value| Real::from_int(i32::from(value)))
}

proptest! {
    #[test]
    fn a_table_steps_by_its_stride(base in any::<u32>(), stride in any::<u32>(), index in any::<u32>()) {
        let wide = u64::from(index).wrapping_mul(u64::from(stride)).wrapping_add(u64::from(base));
        prop_assert_eq!(Table { base, stride }.at(index), low(wide));
    }

    #[test]
    fn words_and_pairs_are_counted(count in any::<u32>()) {
        prop_assert_eq!(word_bytes(count), low(u64::from(count).saturating_mul(4)));
        prop_assert_eq!(pair_words(count), low(u64::from(count).saturating_mul(2)));
    }

    #[test]
    fn a_line_is_as_long_as_its_pixels(across in any::<usize>(), each in 0usize..32) {
        let wide = u128::try_from(across).unwrap_or_default().wrapping_mul(u128::try_from(each).unwrap_or_default());
        prop_assert_eq!(Line { across, each }.bytes(), usize::try_from(wide).unwrap_or(usize::MAX));
    }

    #[test]
    fn rows_are_a_pitch_apart(pitch in any::<u32>(), row in any::<u32>()) {
        let product = u64::from(pitch).wrapping_mul(u64::from(row));
        prop_assert_eq!(Pitch(pitch).offset(row), u32::try_from(product).unwrap_or(u32::MAX));
        let sum = u64::from(pitch).wrapping_add(u64::from(row));
        prop_assert_eq!(First(pitch).row(row), u32::try_from(sum).unwrap_or(u32::MAX));
    }

    #[test]
    fn two_words_make_one_number(low_word in any::<u32>(), high in any::<u32>()) {
        let joined = Halves { low: low_word, high }.joined();
        prop_assert_eq!(joined.to_le_bytes().to_vec(), [low_word.to_le_bytes(), high.to_le_bytes()].concat());
    }

    #[test]
    fn a_word_is_read_where_it_lies(words in proptest::collection::vec(any::<u32>(), 0..6), at in 0usize..8) {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        prop_assert_eq!(word_at(&bytes, at), words.get(at).copied());
    }

    #[test]
    fn odd_levels_run_right_to_left(level in any::<u32>()) {
        prop_assert_eq!(right_to_left(level), level & 1 == 1);
    }

    #[test]
    fn dips_scale_by_the_dots_of_an_inch(width in any::<i16>(), height in any::<i16>()) {
        let size = reals([width, height]);
        let dots = reals([192, 48]);
        let scale = per_dip(dots);
        prop_assert_eq!(scale, [Real::of(2.0), Real::of(0.5)]);
        let halved = [f32::from(width) / 2.0, f32::from(height) * 2.0].map(Real::of);
        prop_assert_eq!(Pixels(size).dips(scale), halved);
    }

    #[test]
    fn a_placed_rectangle_has_these_edges(x in any::<i16>(), y in any::<i16>(), width in any::<i16>(), height in any::<i16>(), offset in any::<i16>()) {
        let placed = Placed { origin: reals([x, y]), size: reals([width, height]) };
        let [left, top, right, bottom] = placed.edges();
        let sums = [i32::from(x).saturating_add(i32::from(width)), i32::from(y).saturating_add(i32::from(height))].map(Real::from_int);
        prop_assert_eq!(([left, top], [right, bottom]), (reals([x, y]), sums));
        prop_assert_eq!(extent(placed.edges()), reals([width, height]));
        let down = [i32::from(x), i32::from(y).saturating_add(i32::from(offset))].map(Real::from_int);
        prop_assert_eq!(placed.lowered(reals([offset])[0]).origin, down);
    }

    #[test]
    fn colors_and_opacities_multiply(red in 0i16..=1, alpha in any::<i16>()) {
        prop_assert_eq!(in_bytes(reals([red, 1, 0])), [i32::from(red).saturating_mul(255), 255, 0].map(Real::from_int));
        let one = reals([alpha, 1]);
        prop_assert_eq!(Opacity { alpha: one[0], brush: one[1] }.both(), one[0]);
    }

    #[test]
    fn a_pen_places_dots(x in any::<i16>(), y in any::<i16>(), left in any::<i16>(), top in any::<i16>()) {
        let [x, y, left, top] = [x, y, left, top].map(i32::from);
        let pen = Pen([x, y]);
        prop_assert_eq!(pen.corner(Bearing { left, top }), [x.saturating_add(left), y.saturating_sub(top)]);
        let [near_x, near_y, far_x, far_y] = pen.dot(Cell { column: left, row: top });
        prop_assert_eq!([near_x, near_y], [x.saturating_add(left), y.saturating_add(top)]);
        prop_assert_eq!([far_x, far_y], [near_x.saturating_add(1), near_y.saturating_add(1)]);
    }
}
