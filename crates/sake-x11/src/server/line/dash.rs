//! 破線の並びと、幅 0 の破線の画素 (Xorg の `fbBresDash`)。
//!
//! 線の始めから長い軸の向きに一画素進むごとに、並びを一つ進む。奇数個の並びは二度繰り返した並びになる。偶数番目の区切りは
//! 前景で描き、奇数番目の区切りは line-style が `DoubleDash` なら背景で描く。

use sake_geom::{Point, Rect};

use super::{Step, joined, walk};

/// 破線の並びと、線の始めの並びの中の位置。
#[derive(Clone, Debug)]
pub(in crate::server) struct Dashes {
    pub(in crate::server) offset: u16,
    /// 区切りの長さ。偶数個で、どれも 0 でない。
    lengths: Vec<u8>,
}

impl Default for Dashes {
    fn default() -> Dashes {
        Dashes { offset: 0, lengths: vec![4, 4] }
    }
}

impl Dashes {
    /// 区切りの長さを替える。空か 0 を含む並びは受けず、偽を返す。
    pub(in crate::server) fn set(&mut self, given: &[u8]) -> bool {
        if given.is_empty() || given.contains(&0) {
            return false;
        }
        self.lengths = if given.len().is_multiple_of(2) { given.to_vec() } else { [given, given].concat() };
        true
    }

    /// 区切りの長さだけを `from` から写す。
    pub(in crate::server) fn take_lengths(&mut self, from: &Dashes) {
        self.lengths.clone_from(&from.lengths);
    }

    /// 線の始めから `distance` の画素が、偶数番目の区切りにあるか。
    fn even(&self, distance: u64) -> bool {
        let total: u64 = self.lengths.iter().map(|&length| u64::from(length)).sum();
        let mut rest = distance.saturating_add(u64::from(self.offset)).checked_rem(total).unwrap_or_default();
        let mut even = true;
        for &length in &self.lengths {
            match rest.checked_sub(u64::from(length)) {
                Some(beyond) => rest = beyond,
                None => break,
            }
            even = !even;
        }
        even
    }
}

/// 描く色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ink {
    Foreground,
    Background,
}

/// 同じ色の続く画素のまとまり。描く順に並べる。
pub(super) type Runs = Vec<(Ink, Vec<Rect<i32>>)>;

fn add(runs: &mut Runs, ink: Ink, at: Point<i32>) {
    match runs.last_mut() {
        Some((last, areas)) if *last == ink => joined(areas, at),
        _ => {
            let mut areas = Vec::new();
            joined(&mut areas, at);
            runs.push((ink, areas));
        }
    }
}

/// 一続きの線 `steps` を破線で描く画素を `runs` に足す。`double` は背景の区切りも描く。
pub(super) fn dashed(runs: &mut Runs, steps: &[Step], dashes: &Dashes, double: bool) {
    let mut start = 0_u64;
    for &step in steps {
        let mut distance = start;
        for at in walk(step) {
            if dashes.even(distance) {
                add(runs, Ink::Foreground, at);
            } else if double {
                add(runs, Ink::Background, at);
            }
            distance = distance.saturating_add(1);
        }
        let across = step.from.x.abs_diff(step.to.x);
        start = start.saturating_add(u64::from(across.max(step.from.y.abs_diff(step.to.y))));
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Dashes;

    proptest! {
        #[test]
        fn dashes_repeat_and_follow_their_lengths(given in proptest::collection::vec(1_u8..20, 1..6), offset in any::<u16>(), distance in 0_u64..2_000) {
            let mut dashes = Dashes { offset, ..Dashes::default() };
            prop_assert!(dashes.set(&given));
            let doubled: Vec<u8> = if given.len().is_multiple_of(2) { given.clone() } else { [given.clone(), given].concat() };
            let pattern: Vec<bool> = doubled.iter().enumerate().flat_map(|(at, &length)| core::iter::repeat_n(at.is_multiple_of(2), usize::from(length))).collect();
            let index = usize::try_from(distance.saturating_add(u64::from(offset))).unwrap().checked_rem(pattern.len()).unwrap();
            let even = dashes.even(distance);
            prop_assert_eq!(Some(&even), pattern.get(index));
        }
    }
}
