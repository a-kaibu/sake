//! 多すぎる候補からの選び方。

use std::collections::BTreeSet;

/// 一つの変更に関わる試験・証明のうち、走らせる数の上限。どの試験も通る関数 (実行ファイルの読み込みなど) を壊せば多くの試験が落ちるので、
/// 標本で分かる。残りは毎朝の全件が確かめる。
pub const SAMPLE: usize = 8;

/// 走らせるもの。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice<T> {
    /// 全て。
    All,
    /// これだけ。
    Some(T),
}

/// 並び `items` から等間隔に `limit` 個まで。
pub fn spread<T>(items: Vec<T>, limit: usize) -> impl Iterator<Item = T> {
    let (length, count) = (items.len(), limit.min(items.len()));
    let mut kept = (0..count).filter_map(move |at: usize| at.checked_mul(length)?.checked_div(count)).peekable();
    items.into_iter().enumerate().filter(move |(at, _)| kept.next_if_eq(at).is_some()).map(|(_, item)| item)
}

/// `chosen` に足して、どの組も、全てか [`SAMPLE`] 個以上を含むようにする。
///
/// 小さい組から選び、既に選んだものを数えに入れる。作るもの (`built` の答え) が一つ増えるごとに時間がかかるので、もう作ることに決まったものの中に
/// 足りるだけあれば、その中から選ぶ。候補は `weight` の軽いものから重いものまで等間隔に採る。
pub fn sample<T: Ord + Clone>(mut groups: Vec<BTreeSet<T>>, chosen: &mut BTreeSet<T>, built: impl Fn(&T) -> &str, weight: impl Fn(&T) -> usize) {
    groups.sort_by_key(BTreeSet::len);
    for group in groups {
        let left: Vec<&T> = group.difference(chosen).collect();
        let wanted = SAMPLE.saturating_sub(group.len().saturating_sub(left.len())).min(left.len());
        let ready: BTreeSet<&str> = chosen.iter().map(&built).collect();
        let near: Vec<&T> = left.iter().copied().filter(|item| ready.contains(built(item))).collect();
        let mut from = if near.len() >= wanted { near } else { left };
        from.sort_by_key(|item| (weight(item), *item));
        let more: Vec<T> = spread(from, wanted).cloned().collect();
        chosen.extend(more);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_is_picked_evenly() {
        assert_eq!(spread(vec!["a", "b", "c", "d"], 2).collect::<Vec<_>>(), ["a", "c"]);
        assert_eq!(spread(vec!["a"], 2).collect::<Vec<_>>(), ["a"]);
        assert_eq!(spread(Vec::<u8>::new(), 2).count(), 0);
        assert_eq!(spread(vec![1, 2], 0).count(), 0);
    }

    fn numbered(package: &str) -> BTreeSet<String> {
        (0..50).map(|at| format!("{package} t{at:03}")).collect()
    }

    fn package(name: &str) -> &str {
        name.split(' ').next().unwrap_or(name)
    }

    fn picked(groups: Vec<BTreeSet<String>>) -> BTreeSet<String> {
        let mut chosen = BTreeSet::new();
        sample(groups, &mut chosen, |name| package(name), |_| 0);
        chosen
    }

    #[test]
    fn a_wide_group_is_sampled_from_narrow_to_wide() {
        let chosen = picked(vec![numbered("a"), BTreeSet::from(["a t007".to_owned()])]);
        assert_eq!(chosen.len(), SAMPLE);
        assert!(chosen.contains("a t007") && chosen.contains("a t000") && chosen.last().is_some_and(|last| last.as_str() > "a t040"));
    }

    #[test]
    fn a_wide_group_is_sampled_from_what_is_already_built() {
        let own = BTreeSet::from(["b own".to_owned()]);
        let wide: BTreeSet<String> = numbered("a").union(&numbered("b")).cloned().collect();
        assert!(picked(vec![wide, own.clone()]).iter().all(|name| package(name) == "b"));
        // 足りなければ、他からも採る。
        let few: BTreeSet<String> = numbered("a").into_iter().chain(["b t000".to_owned()]).collect();
        assert_eq!(picked(vec![few, own.clone()]).difference(&own).count(), SAMPLE);
    }
}
