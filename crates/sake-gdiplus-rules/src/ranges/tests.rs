use proptest::prelude::*;
use sake_vector::real::Real;

use super::{Asked, Row, pieces, span};

fn row(start: usize, edges: &[i32]) -> Row {
    Row { start, edges: edges.iter().map(|edge| Real::from_int(*edge)).collect(), top: Real::ZERO, bottom: Real::from_int(16) }
}

#[test]
fn a_range_to_the_end_of_a_line_runs_back_from_the_last_letter() {
    // "ab    " : 数える最後の字の右の端は 30。
    let rows = [row(0, &[13, 21, 30, 38, 46, 54, 30])];
    let across = |range| pieces(&rows, range).first().map(|piece| (piece.ends[0], piece.ends[2]));
    let both = |left, right| Some((Real::from_int(left), Real::from_int(right)));
    assert_eq!(across(0..6), both(13, 30));
    assert_eq!(across(3..6), both(30, 38));
    assert_eq!(across(5..6), both(30, 54));
    assert_eq!(across(2..6), None);
    assert_eq!(across(4..5), both(46, 54));
}

#[test]
fn a_backward_count_takes_the_letters_before_the_start() {
    assert_eq!(span(Asked { first: 4, count: -2 }, 7), Some(2..4));
    assert_eq!(span(Asked { first: -1, count: 3 }, 7), None);
    assert_eq!(span(Asked { first: 5, count: 10 }, 7), None);
    assert_eq!(span(Asked { first: 7, count: 0 }, 7), Some(7..7));
    assert_eq!(span(Asked { first: 7, count: 1 }, 7), None);
}

proptest! {
    #[test]
    fn a_span_stays_in_the_text(first in any::<i32>(), count in any::<i32>(), length in 0_usize..100) {
        if let Some(letters) = span(Asked { first, count }, length) {
            prop_assert!(letters.start <= letters.end && letters.end <= length);
        }
    }

    #[test]
    fn pieces_have_width(edges in proptest::collection::vec(-100_i32..100, 1..8), from in 0_usize..8, to in 0_usize..8, start in 0_usize..4) {
        for piece in pieces(&[row(start, &edges)], from..to) {
            prop_assert!(piece.ends[0].below(piece.ends[2]));
        }
    }
}
