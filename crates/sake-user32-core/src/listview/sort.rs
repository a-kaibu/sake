//! LVM_SORTITEMS の比べる順。
//!
//! Windows 実機 (guest/listsort.golden): 併合整列。前の半分 (端数は後ろの半分) を並べてから後ろの半分を並べ、併合では
//! 両方の先頭を比べて、答えが 0 以下なら前の半分のものを先に取る。

use super::rows::Row;
use sake_save::Save;

/// 残っている仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Task {
    /// `start` からの `len` 個を並べる。
    Sort { start: usize, len: usize },
    /// `start` からの `len` 個の、並んだ前の半分と後ろの半分を併合する。
    Merge { start: usize, len: usize },
}

/// 進めている併合。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Merging {
    /// 前の半分の写し。
    front: Vec<u32>,
    /// 写しから取った数。
    taken: usize,
    /// 後ろの半分の次の位置。
    back: usize,
    /// 次に置く位置。
    put: usize,
    /// 併合する範囲の終わり。
    end: usize,
}

/// 比べる関数を呼んでいる途中の LVM_SORTITEMS。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    /// 比べる関数の番地。
    pub compare: u32,
    /// 比べる関数に渡す値 (wParam)。
    pub value: u32,
    /// 並べ替え。
    pub sorting: Sorting,
}

/// 途中の並べ替え。並びの値は、始めたときの位置。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Sorting {
    order: Vec<u32>,
    tasks: Vec<Task>,
    merging: Option<Merging>,
}

impl Sorting {
    /// `count` 個の並べ替えを始める。
    #[must_use]
    pub fn new(count: u32) -> Self {
        let order: Vec<u32> = (0..count).collect();
        let tasks = vec![Task::Sort { start: 0, len: order.len() }];
        Self { order, tasks, merging: None }
    }

    /// 次に比べる組 (始めたときの位置)。並べ終えたら `None`。答えを [`Sorting::answer`] に渡すまで同じ組。
    ///
    /// # 契約
    /// - 後: 併合整列の次の比べ合わせ @test(comparisons_are_those_of_a_merge_sort)
    pub fn pair(&mut self) -> Option<(u32, u32)> {
        loop {
            if let Some(merging) = &mut self.merging {
                let front = merging.front.get(merging.taken).copied();
                let back = self.order.get(merging.back).copied().filter(|_| merging.back < merging.end);
                if let (Some(front), Some(back)) = (front, back) {
                    return Some((front, back));
                }
                // 後ろの半分が尽きたら前の半分の残りを置く。後ろの半分の残りはもう置いてある。
                if let Some(rest) = merging.front.get(merging.taken..)
                    && let Some(into) = self.order.get_mut(merging.put..merging.put.saturating_add(rest.len()))
                {
                    into.copy_from_slice(rest);
                }
                self.merging = None;
            }
            match self.tasks.pop()? {
                Task::Sort { len: 0 | 1, .. } => {}
                Task::Sort { start, len } => {
                    let half = len / 2;
                    let rest = Task::Sort { start: start.saturating_add(half), len: len.saturating_sub(half) };
                    self.tasks.extend([Task::Merge { start, len }, rest, Task::Sort { start, len: half }]);
                }
                Task::Merge { start, len } => {
                    let back = start.saturating_add(len / 2);
                    let front = self.order.get(start..back)?.to_vec();
                    self.merging = Some(Merging { front, taken: 0, back, put: start, end: start.saturating_add(len) });
                }
            }
        }
    }

    /// [`Sorting::pair`] の組の比べた答え (比べる関数の int)。
    ///
    /// # 契約
    /// - 後: 0 以下なら前の半分のもの、正なら後ろの半分のものを次に置く @test(comparisons_are_those_of_a_merge_sort)
    pub fn answer(&mut self, result: i32) {
        let Some(merging) = &mut self.merging else { return };
        let chosen = if result <= 0 {
            let chosen = merging.front.get(merging.taken).copied();
            merging.taken = merging.taken.saturating_add(1);
            chosen
        } else {
            let chosen = self.order.get(merging.back).copied();
            merging.back = merging.back.saturating_add(1);
            chosen
        };
        if let (Some(chosen), Some(into)) = (chosen, self.order.get_mut(merging.put)) {
            *into = chosen;
            merging.put = merging.put.saturating_add(1);
        }
    }

    /// 並べ終えた並び: 新しい位置ごとの、始めたときの位置。
    #[must_use]
    pub fn order(&self) -> &[u32] {
        &self.order
    }
}

/// 項目を並び `order` (新しい位置ごとの元の位置) に替え、起点 `mark` は指していた項目に付いて行く。並びが項目の数の
/// 並べ替えでなければ何も変えず `None`。
///
/// # 契約
/// - 後: 上の通り @test(rows_and_the_mark_follow_the_order)
pub fn reorder(rows: &mut Vec<Row>, mark: &mut Option<u32>, order: &[u32]) -> Option<()> {
    let mut held: Vec<Option<Row>> = rows.iter().cloned().map(Some).collect();
    let moved: Option<Vec<Row>> = order.iter().map(|&from| held.get_mut(usize::try_from(from).ok()?)?.take()).collect();
    match moved {
        Some(moved) if moved.len() == held.len() => {
            *rows = moved;
            if let Some(marked) = *mark
                && let Some(at) = order.iter().position(|&from| from == marked)
            {
                *mark = u32::try_from(at).ok();
            }
            Some(())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Sorting, reorder};
    use crate::listview::rows::Row;
    use proptest::prelude::{prop, prop_assert_eq, proptest};

    /// 位置 `at` の項目の鍵。
    fn key(keys: &[i32], at: u32) -> i32 {
        keys[usize::try_from(at).unwrap()]
    }

    /// 再帰で書いた併合整列。比べた組を `asked` に記録する。
    fn model(items: &[u32], keys: &[i32], asked: &mut Vec<(u32, u32)>) -> Vec<u32> {
        if items.len() < 2 {
            return items.to_vec();
        }
        let (front, back) = items.split_at(items.len() / 2);
        let mut front = std::collections::VecDeque::from(model(front, keys, asked));
        let mut back = std::collections::VecDeque::from(model(back, keys, asked));
        let mut out = Vec::new();
        while let (Some(&first), Some(&second)) = (front.front(), back.front()) {
            asked.push((first, second));
            out.extend(if key(keys, first) <= key(keys, second) { front.pop_front() } else { back.pop_front() });
        }
        out.extend(front);
        out.extend(back);
        out
    }

    proptest! {
        /// 組の順も並びの結果も、再帰の併合整列と同じ。
        #[test]
        fn comparisons_are_those_of_a_merge_sort(keys in prop::collection::vec(0i32..5, 0..40)) {
            let count = u32::try_from(keys.len()).unwrap();
            let mut expected = Vec::new();
            let sorted = model(&(0..count).collect::<Vec<_>>(), &keys, &mut expected);
            let mut sorting = Sorting::new(count);
            let mut asked = Vec::new();
            while let Some((front, back)) = sorting.pair() {
                asked.push((front, back));
                sorting.answer(key(&keys, front).saturating_sub(key(&keys, back)));
            }
            prop_assert_eq!(asked, expected);
            prop_assert_eq!(sorting.order(), sorted);
        }

        /// 項目と起点は並びに付いて行き、並べ替えでない並びは何も変えない。
        #[test]
        fn rows_and_the_mark_follow_the_order(order in prop::collection::vec(0u32..4, 0..5), marked in 0u32..3) {
            let mut rows = Row::blank(3);
            for (param, row) in (0u32..).zip(rows.iter_mut()) {
                row.param = param;
            }
            let mut mark = Some(marked);
            let done = reorder(&mut rows, &mut mark, &order);
            let mut sorted = order.clone();
            sorted.sort_unstable();
            prop_assert_eq!(done.is_some(), sorted == [0, 1, 2]);
            let params: Vec<u32> = rows.iter().map(|row| row.param).collect();
            let expected = if done.is_some() { order } else { vec![0, 1, 2] };
            prop_assert_eq!(mark.and_then(|at| params.get(usize::try_from(at).unwrap()).copied()), Some(marked));
            prop_assert_eq!(params, expected);
        }
    }
}
