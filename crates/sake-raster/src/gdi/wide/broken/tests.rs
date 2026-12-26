//! 破線の切り方の性質。

use sake_geom::Point;
use super::{Broken, FINE, Ruler, Uncut, cut, measure};
use crate::gdi::figure::{Figure, Spot, whole};
use crate::gdi::wide::Cap;
use crate::gdi::wide::track::Track;
use proptest::prelude::*;

fn corners() -> impl Strategy<Value = Vec<(i64, i64)>> {
    proptest::collection::vec((0i64..60, 0i64..60), 2..7)
}

fn track(corners: &[(i64, i64)], closed: bool) -> Option<Track> {
    let spots: Vec<Spot> = corners.iter().map(|&(x, y)| whole(Point { x, y })).collect();
    Figure::polyline(&spots, closed).map(|figure| Track::new(&figure))
}

/// 通り道の長さ。
fn length(track: &Track) -> i128 {
    track.ways.iter().map(|way| measure(way.chord, FINE)).fold(0, i128::saturating_add)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 開いた通り道の区間は、点灯の帯のうち始まりが通り道の中にあるものの数だけあり、長さの合計は通り道を越えない。
    #[test]
    fn an_open_track_is_cut_once_per_lit_run(corners in corners(), runs in proptest::collection::vec(1u64..300, 2..=6)) {
        let Some(track) = track(&corners, false) else { return Ok(()) };
        let total = Ruler::new(&track, FINE).length;
        prop_assert_eq!(total, length(&track));
        let (mut from, mut lit) = (0i128, 0usize);
        for (index, &run) in runs.iter().cycle().enumerate() {
            if from >= total {
                break;
            }
            lit = lit.saturating_add(usize::from(index % 2 == 0));
            from = from.saturating_add(i128::from(run).saturating_mul(FINE));
        }
        let pieces = cut(&track, &runs).map(|dashes| dashes.len());
        prop_assert!(pieces == Ok(lit) || pieces == Err(Uncut::Undecided));
    }

    /// 全体が最初の点灯の帯より短い閉じた通り道は、閉じたまま返る。
    #[test]
    fn a_closed_track_inside_the_first_run_stays_closed(corners in corners()) {
        let Some(track) = track(&corners, true) else { return Ok(()) };
        if track.len() < 2 {
            return Ok(());
        }
        let dashes = cut(&track, &[1_000_000, 16]);
        prop_assert_eq!(dashes.map(|dashes| dashes.into_iter().map(|dash| (dash.track, dash.seam)).collect::<Vec<_>>()), Ok(vec![(track.clone(), None)]));
    }

    /// 軸に沿う線は長さを切り捨てないので、切る点はいつも定まる。
    #[test]
    fn a_track_along_the_axes_is_always_decided(steps in proptest::collection::vec(1i64..60, 2..7), runs in proptest::collection::vec(1u64..300, 2..=6)) {
        let (mut x, mut y) = (0i64, 0i64);
        let mut corners = vec![(x, y)];
        for (index, &step) in steps.iter().enumerate() {
            if index % 2 == 0 {
                x = x.saturating_add(step);
            } else {
                y = y.saturating_add(step);
            }
            corners.push((x, y));
        }
        let track = track(&corners, false).unwrap();
        prop_assert!(cut(&track, &runs).is_ok());
    }

    /// 決まった模様の一周は、端の形によらず同じ長さ。
    #[test]
    fn caps_move_length_from_the_dashes_to_the_gaps(width in 1u32..1000) {
        for broken in [Broken::Dash, Broken::Dot, Broken::DashDot, Broken::DashDotDot] {
            let period = |cap| broken.cycle(width, cap).into_iter().fold(0u64, u64::saturating_add);
            prop_assert_eq!(period(Cap::Flat), period(Cap::Round));
            prop_assert_eq!(period(Cap::Flat), period(Cap::Square));
        }
    }
}

/// 帯が多すぎる輪郭は切らない。
#[test]
fn too_many_runs_are_refused() {
    let long = track(&[(0, 0), (10_000_000, 0)], false).unwrap();
    assert!(matches!(cut(&long, &[16, 16]), Err(Uncut::TooMany)));
}

/// 長さの刻みで切る点の丸めが変わる斜めの線は切らない。
#[test]
fn a_cut_beside_a_rounding_half_is_refused() {
    let slant = track(&[(0, 0), (13, 198)], false).unwrap();
    assert!(matches!(cut(&slant, &[256, 256]), Err(Uncut::Undecided)));
}
