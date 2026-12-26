//! 状態の機械を、同じアルゴリズムを再帰で書いた関数と照らす。

use core::cmp::Ordering;

use proptest::prelude::*;

use super::{Request, Sort};

type Compare<'c> = dyn FnMut(usize, usize) -> Ordering + 'c;

fn insertion(keys: &mut [usize], first: usize, count: usize, limit: usize, compare: &mut Compare<'_>) -> bool {
    let mut swaps = 0_usize;
    for at in first.saturating_add(1)..first.saturating_add(count) {
        let mut place = at;
        while place > first && compare(keys[place.saturating_sub(1)], keys[place]) == Ordering::Greater {
            keys.swap(place, place.saturating_sub(1));
            place = place.saturating_sub(1);
            swaps = swaps.saturating_add(1);
            if swaps > limit {
                return false;
            }
        }
    }
    true
}

fn median(keys: &[usize], a: usize, b: usize, c: usize, compare: &mut Compare<'_>) -> usize {
    if compare(keys[a], keys[b]) == Ordering::Less {
        if compare(keys[b], keys[c]) == Ordering::Less {
            b
        } else if compare(keys[a], keys[c]) == Ordering::Less {
            c
        } else {
            a
        }
    } else if compare(keys[b], keys[c]) == Ordering::Greater {
        b
    } else if compare(keys[a], keys[c]) == Ordering::Less {
        a
    } else {
        c
    }
}

fn heap(part: &mut [usize], compare: &mut Compare<'_>) {
    let count = part.len();
    for root in (1..=count.wrapping_div(2)).rev() {
        let mut parent = root;
        while parent.saturating_mul(2) <= count {
            let mut child = parent.saturating_mul(2);
            if child < count && compare(part[child.saturating_sub(1)], part[child]) == Ordering::Less {
                child = child.saturating_add(1);
            }
            let (above, below) = (parent.saturating_sub(1), child.saturating_sub(1));
            if compare(part[below], part[above]) != Ordering::Greater {
                break;
            }
            part.swap(above, below);
            parent = child;
        }
    }
    for size in (1..count).rev() {
        let kept = part[size];
        part[size] = part[0];
        let mut hole = 1_usize;
        while hole.saturating_mul(2) <= size {
            let mut child = hole.saturating_mul(2);
            if child < size && compare(part[child.saturating_sub(1)], part[child]) == Ordering::Less {
                child = child.saturating_add(1);
            }
            part[hole.saturating_sub(1)] = part[child.saturating_sub(1)];
            hole = child;
        }
        while hole > 1 && compare(kept, part[hole.wrapping_div(2).saturating_sub(1)]) != Ordering::Less {
            part[hole.saturating_sub(1)] = part[hole.wrapping_div(2).saturating_sub(1)];
            hole = hole.wrapping_div(2);
        }
        part[hole.saturating_sub(1)] = kept;
    }
}

fn recursive(keys: &mut [usize], mut first: usize, mut count: usize, mut depth: u32, compare: &mut Compare<'_>) {
    loop {
        let Some(deeper) = depth.checked_sub(1) else {
            heap(&mut keys[first..first.saturating_add(count)], compare);
            return;
        };
        depth = deeper;
        if count <= 7 {
            insertion(keys, first, count, usize::MAX, compare);
            return;
        }
        let mut middle = first.saturating_add(count.wrapping_div(2));
        let mut low = first;
        let mut high = first.saturating_add(count.saturating_sub(1));
        if count > 40 {
            let gap = count.wrapping_div(8);
            let twice = gap.saturating_mul(2);
            low = median(keys, low, low.saturating_add(gap), low.saturating_add(twice), compare);
            middle = median(keys, middle.saturating_sub(gap), middle, middle.saturating_add(gap), compare);
            high = median(keys, high.saturating_sub(twice), high.saturating_sub(gap), high, compare);
        }
        middle = median(keys, low, middle, high, compare);
        keys.swap(first, middle);
        let (mut equal_low, mut next) = (first.saturating_add(1), first.saturating_add(1));
        let mut last = first.saturating_add(count.saturating_sub(1));
        let mut equal_high = last;
        let mut swapped = false;
        loop {
            while next <= last {
                let order = compare(keys[next], keys[first]);
                if order == Ordering::Greater {
                    break;
                }
                if order == Ordering::Equal {
                    swapped = true;
                    keys.swap(equal_low, next);
                    equal_low = equal_low.saturating_add(1);
                }
                next = next.saturating_add(1);
            }
            while next <= last {
                let order = compare(keys[last], keys[first]);
                if order == Ordering::Less {
                    break;
                }
                if order == Ordering::Equal {
                    swapped = true;
                    keys.swap(last, equal_high);
                    equal_high = equal_high.saturating_sub(1);
                }
                last = last.saturating_sub(1);
            }
            if next > last {
                break;
            }
            keys.swap(next, last);
            swapped = true;
            next = next.saturating_add(1);
            last = last.saturating_sub(1);
        }
        let end = first.saturating_add(count);
        let run = equal_low.saturating_sub(first).min(next.saturating_sub(equal_low));
        for at in 0..run {
            keys.swap(first.saturating_add(at), next.saturating_sub(run).saturating_add(at));
        }
        let run = equal_high.saturating_sub(last).min(end.saturating_sub(equal_high).saturating_sub(1));
        for at in 0..run {
            keys.swap(next.saturating_add(at), end.saturating_sub(run).saturating_add(at));
        }
        if !swapped && insertion(keys, first, count, count.wrapping_div(4).saturating_add(1), compare) {
            return;
        }
        let left = next.saturating_sub(equal_low);
        let right = equal_high.saturating_sub(last);
        let (below, above) = ((first, left), (end.saturating_sub(right), right));
        let (sooner, rest) = if left <= right { (below, above) } else { (above, below) };
        if sooner.1 > 1 {
            recursive(keys, sooner.0, sooner.1, depth, compare);
        }
        if rest.1 <= 1 {
            return;
        }
        (first, count) = rest;
    }
}

/// 状態の機械を、再帰で書いた整列と照らす。`depth` を指せば、そこから始める。
fn matches_the_recursive_sort(keys: &[usize], depth: Option<u32>) -> Result<(), TestCaseError> {
    // (要素は鍵と初めの位置。同じ鍵の要素を見分ける)
    let elements: Vec<usize> = keys.iter().enumerate().map(|(at, key)| key.saturating_mul(1000).saturating_add(at)).collect();
    let order = |a: usize, b: usize| a.wrapping_div(1000).cmp(&b.wrapping_div(1000));
    let (mut expected, mut seen) = (elements.clone(), Vec::new());
    let count = expected.len();
    let mut sort = Sort::new(count);
    if let Some(depth) = depth {
        sort.span.depth = depth;
    }
    let limit = sort.span.depth;
    recursive(&mut expected, 0, count, limit, &mut |a, b| {
        seen.push((a, b));
        order(a, b)
    });
    let (mut actual, mut asked, mut kept) = (elements, Vec::new(), 0);
    let mut answer = Ordering::Equal;
    loop {
        match sort.step(answer) {
            Request::Compare(a, b) => {
                asked.push((actual[a], actual[b]));
                answer = order(actual[a], actual[b]);
            }
            Request::CompareKept(at) => {
                asked.push((kept, actual[at]));
                answer = order(kept, actual[at]);
            }
            Request::Swap(a, b) => actual.swap(a, b),
            Request::Keep(at) => kept = actual[at],
            Request::Move { from, to } => actual[to] = actual[from],
            Request::Put(to) => actual[to] = kept,
            Request::Done => break,
        }
    }
    prop_assert_eq!(&actual, &expected);
    prop_assert_eq!(asked, seen);
    prop_assert!(actual.windows(2).all(|pair| order(pair[0], pair[1]) != Ordering::Greater));
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 状態の機械は、再帰で書いた整列と同じ組を同じ順に比べ、同じ並びにする。
    #[test]
    fn the_requests_are_those_of_the_recursive_sort(keys in (1..50_usize).prop_flat_map(|range| proptest::collection::vec(0..range, 0..300))) {
        matches_the_recursive_sort(&keys, None)?;
    }

    /// 深さがすぐ尽きる (ヒープ整列になる) ときも同じ。
    #[test]
    fn the_heap_sort_is_that_of_the_recursive_sort(
        keys in (1..50_usize).prop_flat_map(|range| proptest::collection::vec(0..range, 0..100)),
        depth in 0..3_u32,
    ) {
        matches_the_recursive_sort(&keys, Some(depth))?;
    }
}
