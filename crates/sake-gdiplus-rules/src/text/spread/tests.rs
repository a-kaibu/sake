use super::{Cell, Fit, fit_summed, inner, tail_counts};
use proptest::prelude::*;

fn cells(blanks: bool) -> impl Strategy<Value = Vec<Cell>> {
    let cell = (500_i64..3000, 1_i32..30, any::<bool>()).prop_map(move |(nominal, step, blank)| Cell { nominal, untracked: nominal, step, blank: blank && blanks });
    prop::collection::vec(cell, 0..40)
}

fn fit() -> impl Strategy<Value = Fit> {
    (0_i64..64, 0_i64..40, prop::option::of(0_i64..600)).prop_map(|(em, limit, room)| Fit { scale: em.saturating_mul(32), upm: 2048, limit, room })
}

fn total(widths: &[i64]) -> i64 {
    widths.iter().sum()
}

proptest! {
    #[test]
    fn leading_and_trailing_blanks_keep_their_step(cells in cells(true), fit in fit()) {
        let fitted = fit_summed(&cells, fit);
        let inside = inner(&cells);
        prop_assert_eq!(fitted.widths.len(), cells.len());
        for (at, (cell, width)) in cells.iter().zip(&fitted.widths).enumerate() {
            if !inside.contains(&at) {
                prop_assert_eq!(*width, i64::from(cell.step));
            }
        }
    }

    #[test]
    fn alignment_absorbs_at_most_the_limit_and_one_em(cells in cells(true), fit in fit()) {
        let absorbed = fit_summed(&cells, fit).absorbed;
        if fit.room.is_some() {
            prop_assert_eq!(absorbed, 0);
        } else {
            let cap = fit.upm.saturating_mul(fit.scale) >> 16;
            prop_assert!(absorbed >= fit.limit.saturating_neg() && absorbed <= cap);
        }
    }

    #[test]
    fn letters_without_blanks_take_the_whole_rest(cells in cells(false), fit in fit()) {
        prop_assume!(cells.len() > 1 && fit.room.is_none());
        let fitted = fit_summed(&cells, fit);
        let stepped: i64 = cells.iter().map(|cell| i64::from(cell.step).saturating_mul(16)).sum();
        let measured = cells.iter().map(|cell| cell.nominal).sum::<i64>().saturating_mul(fit.scale).checked_div(4096).unwrap_or(0);
        let delta = measured.saturating_sub(stepped).saturating_add(8).checked_div(16).unwrap_or(0);
        let steps: i64 = cells.iter().map(|cell| i64::from(cell.step)).sum();
        prop_assert_eq!(total(&fitted.widths).saturating_sub(steps), delta.saturating_sub(fitted.absorbed));
    }
}

proptest! {
    #[test]
    fn a_run_that_does_not_open_a_typographic_line_counts_the_tail(units in prop::collection::vec(any::<u16>(), 0..8)) {
        prop_assert!(tail_counts(false, units));
    }

    #[test]
    fn an_opening_run_with_kana_does_not(before in prop::collection::vec(any::<u16>(), 0..4), kana in 0x3042_u16..=0x3093) {
        prop_assert!(!tail_counts(true, before.into_iter().chain([kana])));
    }
}
