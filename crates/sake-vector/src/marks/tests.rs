//! 旗で切る線の性質。

use proptest::prelude::*;

use super::{Flags, Rim, Run};
use crate::figure::{Contour, Piece};
use crate::pen::Cap;
use crate::real::Real;

/// 始めの点 (0, 0) から、番号ごとに違う点へ行く直線の輪郭。`hidden` は線ごとに引かないか。
fn contour(hidden: &[bool], closed: bool) -> Contour {
    let pieces = (1..).zip(hidden).map(|(x, _)| Piece::Line([Real::from_int(x), Real::ONE])).collect();
    let marks = hidden.iter().map(|&hidden| Flags { hidden, round: false }).collect();
    Contour { start: [Real::ZERO; 2], pieces, marks, closed, filled: true }
}

/// 並びの線の全て。
fn pieces(runs: &[Run]) -> Vec<Piece> {
    runs.iter().flat_map(|run| run.contour.pieces.iter().copied()).collect()
}

proptest! {
    #[test]
    fn runs_keep_exactly_the_drawn_pieces(hidden in prop::collection::vec(any::<bool>(), 1..8), closed in any::<bool>()) {
        let whole = contour(&hidden, closed);
        let runs = whole.runs();
        let found = pieces(&runs);
        let drawn: Vec<Piece> = whole.pieces.iter().zip(&hidden).filter(|(_, hidden)| !**hidden).map(|(piece, _)| *piece).collect();
        prop_assert!(found.starts_with(&drawn));
        // 閉じる線は旗が無いので引く。
        prop_assert!(found.len() == drawn.len() || (closed && Some(found.len()) == drawn.len().checked_add(1)));
        prop_assert!(runs.iter().all(|run| run.contour.marks.iter().all(|mark| !mark.hidden)));
    }

    #[test]
    fn joining_keeps_the_pieces(hidden in prop::collection::vec(any::<bool>(), 1..8), closed in any::<bool>()) {
        let whole = contour(&hidden, closed);
        let (runs, joined) = (whole.runs(), whole.joined());
        prop_assert_eq!(pieces(&joined).len(), pieces(&runs).len());
        let seam = runs.first().is_some_and(|run| run.rims.starts_with(&[Rim::Seam]));
        prop_assert_eq!(joined.len(), if seam && runs.len() > 1 { runs.len().saturating_sub(1) } else if seam { 0 } else { runs.len() });
    }

    #[test]
    fn a_closed_run_of_no_length_is_round(hidden in prop::collection::vec(Just(false), 1..4), closed in any::<bool>()) {
        let whole = contour(&hidden, closed);
        let caps = [Cap::Square, Cap::Triangle];
        for run in whole.runs() {
            prop_assert_eq!(run.still(caps, Cap::Flat), if closed { [Cap::Round; 2] } else { caps });
        }
    }
}

#[test]
fn a_rim_picks_its_cap() {
    assert_eq!(Rim::Whole.cap(Cap::Square, Cap::Round), Cap::Square);
    assert_eq!(Rim::Gap.cap(Cap::Square, Cap::Round), Cap::Round);
    assert_eq!(Rim::Seam.cap(Cap::Square, Cap::Round), Cap::Flat);
}
