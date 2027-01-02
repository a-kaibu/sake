//! 列の表示の並び順 (LVCF_ORDER と LVM_GETCOLUMNORDERARRAY)。
//!
//! Windows 実機 (guest/listorder.golden): 番号 `column` に列を足すと、それ以後の番号は一つ増える。新しい列は iOrder の
//! 位置 (列の数を超えれば末尾) に、LVCF_ORDER が無ければ位置 `column` に入る。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

/// 左から表示する順の列の番号。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Order(Vec<u32>);

/// 足す列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Added {
    /// 列の番号。
    pub column: u32,
    /// LVCF_ORDER の iOrder。
    pub position: Option<u32>,
}

impl Order {
    /// 列を足す。
    ///
    /// # 契約
    /// - 後: 並びは 0 から列の数の手前までの番号の並べ替えのまま @test(an_added_column_keeps_a_permutation)
    pub fn add(&mut self, Added { column, position }: Added) {
        for other in &mut self.0 {
            if *other >= column {
                *other = other.saturating_add(1);
            }
        }
        let wanted = position.absent(Absent::Omitted, column);
        // usize に収まらない位置は、どの列の数より後。
        let at = match usize::try_from(wanted) {
            Ok(at) => at.min(self.0.len()),
            Err(std::num::TryFromIntError { .. }) => self.0.len(),
        };
        self.0.insert(at, column);
    }

    /// 列 `column` を除き、後の番号を一つ減らす。
    ///
    /// # 契約
    /// - 後: 残りの順はそのままで、並びは並べ替えのまま @test(a_removed_column_leaves_a_permutation)
    pub fn remove(&mut self, column: u32) {
        self.0.retain(|&other| other != column);
        for other in &mut self.0 {
            if *other > column {
                *other = other.saturating_sub(1);
            }
        }
    }

    /// 列の数と同じ長さの並べ替え `wanted` に置き換えて真。長さが違えば何も変えず偽。並べ替えでない並びは `None`。
    ///
    /// # 契約
    /// - 後: 真なら並びは `wanted`、ほかは変わらない @test(only_a_permutation_of_the_same_length_is_set)
    pub fn set(&mut self, wanted: &[u32]) -> Option<bool> {
        if wanted.len() != self.0.len() {
            return Some(false);
        }
        let mut sorted = wanted.to_vec();
        sorted.sort_unstable();
        sorted.iter().zip(0u32..).all(|(&column, at)| column == at).then(|| {
            self.0 = wanted.to_vec();
            true
        })
    }

    /// 列の番号の並び。
    #[must_use]
    pub fn columns(&self) -> &[u32] {
        &self.0
    }

    /// 列 0 が左端か (列の無い並びも真)。
    ///
    /// # 契約
    /// - 後: 並びの先頭が 0 か、空なら真 @test(an_added_column_keeps_a_permutation)
    #[must_use]
    pub fn leads_with_the_first(&self) -> bool {
        self.0.first().is_none_or(|&first| first == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Added, Order};
    use proptest::prelude::{any, prop, prop_assert, prop_assert_eq, proptest};

    proptest! {
        /// どの足し方でも番号の並べ替えになり、新しい列は頼んだ位置に入る。
        #[test]
        fn an_added_column_keeps_a_permutation(adds in prop::collection::vec((0u32..16, prop::option::of(any::<u32>())), 0..10)) {
            let mut order = Order::default();
            for (count, (column, position)) in adds.into_iter().enumerate() {
                let column = column.min(u32::try_from(count).unwrap());
                order.add(Added { column, position });
                let mut sorted = order.columns().to_vec();
                sorted.sort_unstable();
                prop_assert_eq!(sorted, (0..=u32::try_from(count).unwrap()).collect::<Vec<_>>());
                let at = usize::try_from(position.unwrap_or(column)).unwrap().min(count);
                prop_assert_eq!(order.columns().get(at), Some(&column));
                prop_assert!(order.leads_with_the_first() == (order.columns().first() == Some(&0)));
            }
        }

        /// 除いた後も並べ替えで、残りの前後は変わらない。
        #[test]
        fn a_removed_column_leaves_a_permutation(count in 1u32..6, removed in 0u32..6, positions in prop::collection::vec(0u32..6, 6)) {
            let mut order = Order::default();
            for (column, position) in (0..count).zip(positions) {
                order.add(Added { column, position: Some(position) });
            }
            let removed = removed.min(count.saturating_sub(1));
            let kept: Vec<u32> = order.columns().iter().filter(|&&column| column != removed).map(|&column| if column > removed { column.saturating_sub(1) } else { column }).collect();
            order.remove(removed);
            prop_assert_eq!(order.columns(), &kept[..]);
            let mut sorted = kept;
            sorted.sort_unstable();
            prop_assert_eq!(sorted, (0..count.saturating_sub(1)).collect::<Vec<_>>());
        }

        /// 同じ長さの並べ替えだけが置かれる。
        #[test]
        fn only_a_permutation_of_the_same_length_is_set(wanted in prop::collection::vec(0u32..4, 0..5)) {
            let mut order = Order::default();
            for column in 0..3 {
                order.add(Added { column, position: None });
            }
            let mut sorted = wanted.clone();
            sorted.sort_unstable();
            let answer = order.set(&wanted);
            prop_assert_eq!(answer, if wanted.len() == 3 { (sorted == [0, 1, 2]).then_some(true) } else { Some(false) });
            let kept = if answer == Some(true) { wanted } else { vec![0, 1, 2] };
            prop_assert_eq!(order.columns(), kept);
        }
    }
}
