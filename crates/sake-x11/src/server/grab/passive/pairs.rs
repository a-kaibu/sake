//! ボタンかキーの番号と、修飾の状態の組の集合。

/// 番号ごとの、状態の旗 (256 個)。
#[derive(Debug, PartialEq, Eq)]
pub(in crate::server) struct Pairs(Vec<[u64; 4]>);

/// 状態 `state` の旗の、何番目の語のどの旗か。
fn place(state: u8) -> (usize, u64) {
    (usize::from(state / 64), 1_u64.wrapping_shl(u32::from(state % 64)))
}

impl Pairs {
    /// `details` の範囲の番号と、`states` の範囲の状態の全部の組。範囲は両端を含む。
    pub(super) fn product(details: (u8, u8), states: (u8, u8)) -> Pairs {
        let mut row = [0_u64; 4];
        for state in states.0..=states.1 {
            let (word, bit) = place(state);
            if let Some(found) = row.get_mut(word) {
                *found |= bit;
            }
        }
        Pairs((0..=u8::MAX).map(|detail| if (details.0..=details.1).contains(&detail) { row } else { [0; 4] }).collect())
    }

    pub(super) fn holds(&self, detail: u8, state: u8) -> bool {
        let (word, bit) = place(state);
        self.0.get(usize::from(detail)).and_then(|row| row.get(word)).is_some_and(|found| found & bit != 0)
    }

    pub(super) fn meets(&self, other: &Pairs) -> bool {
        self.0.iter().zip(&other.0).any(|(a, b)| a.iter().zip(b).any(|(a, b)| a & b != 0))
    }

    pub(super) fn remove(&mut self, other: &Pairs) {
        for (row, taken) in self.0.iter_mut().zip(&other.0) {
            for (word, taken) in row.iter_mut().zip(taken) {
                *word &= !taken;
            }
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.iter().all(|row| *row == [0; 4])
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Pairs;

    fn range() -> impl Strategy<Value = (u8, u8)> {
        (any::<u8>(), any::<u8>()).prop_map(|(a, b)| (a.min(b), a.max(b)))
    }

    fn within((low, high): (u8, u8), value: u8) -> bool {
        (low..=high).contains(&value)
    }

    proptest! {
        #[test]
        fn removing_and_meeting_follow_the_sets(first in (range(), range()), second in (range(), range()), probe in (any::<u8>(), any::<u8>())) {
            let member = |set: ((u8, u8), (u8, u8))| within(set.0, probe.0) && within(set.1, probe.1);
            let overlaps = |a: (u8, u8), b: (u8, u8)| a.0.max(b.0) <= a.1.min(b.1);
            let (mut a, b) = (Pairs::product(first.0, first.1), Pairs::product(second.0, second.1));
            let meets = a.meets(&b);
            prop_assert_eq!(meets, overlaps(first.0, second.0) && overlaps(first.1, second.1));
            a.remove(&b);
            let held = a.holds(probe.0, probe.1);
            prop_assert_eq!(held, member(first) && !member(second));
            let covered = within(second.0, first.0.0) && within(second.0, first.0.1) && within(second.1, first.1.0) && within(second.1, first.1.1);
            prop_assert_eq!(a.is_empty(), covered);
        }
    }
}
