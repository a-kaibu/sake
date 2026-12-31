//! 並べ方の性質。

use proptest::prelude::*;
use sake_ssa::lift::{Ending, Outline};

use super::{direct, forward_order, reaching};

/// 番号 `at` のブロックの番地。
fn start(at: usize) -> u32 {
    u32::try_from(at).unwrap().strict_mul(4)
}

/// ブロック 7 個までの無作為な外形 (番号 0 が入口)。
fn parts() -> impl Strategy<Value = Vec<Outline>> {
    (1usize..8).prop_flat_map(|count| {
        let ending = prop_oneof![Just(Ending::Return), (0..count).prop_map(|to| Ending::Jump(start(to))), (0..count).prop_map(|to| Ending::Fork(start(to))), Just(Ending::Through)];
        prop::collection::vec(ending, count).prop_map(|endings| endings.into_iter().enumerate().map(|(at, ending)| Outline { start: start(at), end: start(at.strict_add(1)), insts: 1, ending }).collect())
    })
}

/// 入口への分岐と自分への分岐を除いて、`from` から `to` へ一つ以上の分岐で着けるか。
fn leads(parts: &[Outline], from: u32, to: u32) -> bool {
    let mut seen = Vec::new();
    let mut waiting = vec![from];
    while let Some(at) = waiting.pop() {
        for part in parts.iter().filter(|part| part.start == at) {
            for next in part.targets().filter(|next| *next != 0 && *next != at && parts.iter().any(|other| other.start == *next)) {
                if next == to {
                    return true;
                }
                if !seen.contains(&next) {
                    seen.push(next);
                    waiting.push(next);
                }
            }
        }
    }
    false
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn an_order_puts_every_branch_forward(parts in parts()) {
        let round = parts.iter().any(|part| part.start != 0 && leads(&parts, part.start, part.start));
        let Some(order) = forward_order(&parts, 0, direct) else {
            prop_assert!(round, "{parts:?}");
            return Ok(());
        };
        prop_assert!(!round, "{parts:?}");
        prop_assert_eq!(order[0], 0);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        prop_assert_eq!(sorted, parts.iter().map(|part| part.start).collect::<Vec<_>>());
        let place = |at: u32| order.iter().position(|one| *one == at);
        for part in &parts {
            for to in part.targets().filter(|to| *to != 0 && *to != part.start && place(*to).is_some()) {
                prop_assert!(place(part.start) < place(to), "{order:?} {parts:?}");
            }
        }
    }

    /// 着けるブロックは、復帰のブロックと、分岐をたどって入口か復帰へ着けるもの。
    #[test]
    fn reaching_blocks_end_at_the_entry_or_a_return(parts in parts()) {
        let returns: Vec<u32> = parts.iter().filter(|part| part.ending == Ending::Return).map(|part| part.start).collect();
        let found = reaching(&parts, 0, &returns, direct);
        let goes = |part: &Outline, seen: &[u32]| part.targets().any(|to| to == 0 || seen.contains(&to));
        for part in &parts {
            let inside = found.contains(&part.start);
            prop_assert_eq!(inside, returns.contains(&part.start) || goes(part, &found), "{:?}", parts);
        }
    }
}
