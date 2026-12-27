//! 字の画素の混ぜ方の性質。

use sake_geom::Point;
use proptest::prelude::*;

use super::super::form::Format;
use super::super::image::{Area, Image};
use super::{Cover, Letters, Stamps};

fn painted(under: [u8; 4], ink: [u8; 3], weights: [u8; 3]) -> [u8; 4] {
    let mut image = Image::new([1, 1], Format { code: 87, alpha: 1 }).unwrap();
    image.paint(Point { x: 0, y: 0 }, under);
    let mut letters = Letters::new(ink);
    letters.add(Area::whole([1, 1].into()), [0, 0].into(), weights);
    letters.lay(&mut image);
    image.color(Point { x: 0, y: 0 }).unwrap()
}

/// 画素は青・緑・赤の順で、重みと色は赤・緑・青の順。
#[test]
fn the_channels_cross_over() {
    assert_eq!(painted([0, 0, 0, 7], [200, 100, 50], [255, 0, 0]), [0, 0, 200, 7]);
    assert_eq!(painted([0, 0, 0, 7], [200, 100, 50], [0, 0, 255]), [50, 0, 0, 7]);
}

#[test]
fn nothing_outside_the_area_is_kept() {
    let mut letters = Letters::new([255; 3]);
    for at in [[-1, 0], [0, -1], [1, 0], [0, 1]].map(Point::from) {
        letters.add(Area::whole([1, 1].into()), at, [255; 3]);
    }
    letters.add(Area::whole([1, 1].into()), [0, 0].into(), [0; 3]);
    assert!(letters.is_empty());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_mix_stays_between_the_colors(under in any::<[u8; 4]>(), ink in any::<[u8; 3]>(), weights in any::<[u8; 3]>()) {
        let mixed = painted(under, ink, weights);
        for (channel, ink) in [(2, ink[0]), (1, ink[1]), (0, ink[2])] {
            prop_assert!((under[channel].min(ink)..=under[channel].max(ink)).contains(&mixed[channel]), "{mixed:?}");
        }
        prop_assert_eq!(mixed[3], under[3]);
    }
}

/// 色が画素ごとに違う字は、下地を透けの分だけ残して色を足し、透けは変えない。範囲の外と透けの無い画素は残さない。
#[test]
fn a_stamp_keeps_what_the_alpha_leaves() {
    let mut image = Image::new([1, 1], Format { code: 87, alpha: 1 }).unwrap();
    image.paint(Point { x: 0, y: 0 }, [255, 255, 100, 7]);
    let mut stamps = Stamps::default();
    stamps.add(Area::whole([1, 1].into()), [1, 0].into(), Cover { color: [9; 3], alpha: [9; 3] });
    stamps.add(Area::whole([1, 1].into()), [0, 0].into(), Cover { color: [9; 3], alpha: [0; 3] });
    assert!(stamps.is_empty());
    stamps.add(Area::whole([1, 1].into()), [0, 0].into(), Cover { color: [10, 0, 50], alpha: [255, 128, 0] });
    assert!(!stamps.is_empty());
    stamps.lay(&mut image);
    assert_eq!(image.color(Point { x: 0, y: 0 }), Some([255, 127, 10, 7]));
}
