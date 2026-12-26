//! HALFTONE の伸縮の性質。

use super::Turned;
use crate::geom::Size;
use super::{Picture, QUANTUM, axis, enlarge, stretched};
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

fn picture(width: usize, height: usize, seed: u32) -> Picture {
    let pixels = (0..width.saturating_mul(height))
        .map(|i| {
            let v = u32::try_from(i).unwrap().wrapping_mul(0x9e37_79b9).wrapping_add(seed);
            let [a, b, c, _] = v.to_le_bytes();
            [a, b, c]
        })
        .collect();
    Picture::new(width, pixels).unwrap()
}

#[test]
fn pictures_refuse_uneven_rows() {
    assert_eq!(Picture::new(0, vec![[0; 3]]), None);
    assert_eq!(Picture::new(2, Vec::new()), None);
    assert_eq!(Picture::new(2, vec![[0; 3]; 3]), None);
    assert_eq!(Picture::new(2, vec![[0; 3]; 4]).map(|p| (p.width(), p.height())), Some((2, 2)));
}

#[test]
fn axis_weights_sum_to_the_quantum() {
    for (source, to) in (1..=64).flat_map(|s| (1..=64).map(move |t| (s, t))) {
        for taps in axis(source, to) {
            assert_eq!(taps.iter().map(|&(_, w)| w).sum::<i64>(), QUANTUM, "{source} → {to}");
        }
    }
}

#[test]
fn large_sources_are_refused_only_when_enlarging() {
    let big = picture(64, 48, 1);
    assert!(stretched(&big, Size { width: 65, height: 48 }).is_none() && stretched(&big, Size { width: 30, height: 96 }).is_none() && stretched(&big, Size { width: 576, height: 96 }).is_none());
    assert!(stretched(&big, Size { width: 128, height: 96 }).is_some());
    assert!(stretched(&big, Size { width: 64, height: 48 }).is_some() && stretched(&big, Size { width: 32, height: 24 }).is_some());
    assert!(stretched(&picture(48, 48, 1), Size { width: 72, height: 64 }).is_some());
}

#[test]
fn flipped_pictures_turn_over_each_axis() {
    let p = Picture::new(2, vec![[1; 3], [2; 3], [3; 3], [4; 3]]).unwrap();
    let values = |p: Picture| p.pixels().iter().map(|x| x.first().copied().unwrap()).collect::<Vec<_>>();
    assert_eq!(values(p.flipped(Turned { across: true, down: false })), [2, 1, 4, 3]);
    assert_eq!(values(p.flipped(Turned { across: false, down: true })), [3, 4, 1, 2]);
    assert_eq!(values(p.flipped(Turned { across: true, down: true })), [4, 3, 2, 1]);
}

proptest! {
    /// 裏返した絵の画素は、裏返した番地の画素。二度裏返すと元に戻る。
    #[test]
    fn a_flip_moves_each_pixel_across(width in 1usize..12, height in 1usize..12, seed: u32, across: bool, down: bool) {
        let (from, turned) = (picture(width, height, seed), Turned { across, down });
        let made = from.flipped(turned);
        prop_assert_eq!((made.width(), made.height()), (width, height));
        for (at, pixel) in made.pixels().iter().enumerate() {
            let (x, y) = (at.checked_rem(width).unwrap(), at.checked_div(width).unwrap());
            let x = if across { width.saturating_sub(x).saturating_sub(1) } else { x };
            let y = if down { height.saturating_sub(y).saturating_sub(1) } else { y };
            prop_assert_eq!(pixel, &from.pixels()[y.saturating_mul(width).saturating_add(x)]);
        }
        prop_assert_eq!(made.flipped(turned), from);
    }

    #[test]
    fn stretched_pictures_have_the_asked_size(sw in 1_usize..12, sh in 1_usize..12, w in 1_usize..20, h in 1_usize..20, seed in any::<u32>()) {
        let out = stretched(&picture(sw, sh, seed), Size { width: w, height: h }).unwrap();
        prop_assert_eq!((out.width(), out.height()), (w, h));
    }

    #[test]
    fn uniform_pictures_stay_uniform(sw in 1_usize..12, sh in 1_usize..12, w in 1_usize..20, h in 1_usize..20, colour in any::<[u8; 3]>()) {
        let source = Picture::new(sw, vec![colour; sw.saturating_mul(sh)]).unwrap();
        let out = stretched(&source, Size { width: w, height: h }).unwrap();
        prop_assert!(out.pixels().iter().all(|p| *p == colour), "{:?}", out.pixels());
    }

    #[test]
    fn taps_stay_inside_the_source(source in 1_usize..200, to in 1_usize..200) {
        for taps in axis(source, to) {
            prop_assert!(taps.iter().all(|&(i, _)| i < source));
        }
    }

    #[test]
    fn enlarged_weights_sum_to_the_quantum(source in 1_usize..64, to in 1_usize..160) {
        if to >= source {
            for taps in enlarge(source, to) {
                prop_assert_eq!(taps.iter().map(|&(_, w)| w).sum::<i64>(), QUANTUM);
                prop_assert!(taps.iter().all(|&(i, _)| i < source));
            }
        }
    }
}
