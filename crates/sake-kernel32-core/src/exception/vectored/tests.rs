use proptest::prelude::*;

use super::{List, Place, Vectored};

/// 番号は二つの一覧を通じて二度使わず、番号の順が呼ぶ順で、外した番号の後も続きから探せる。
#[test]
fn numbers_are_never_reused_and_keep_the_order() {
    let mut vectored = Vectored::new();
    let mut order: Vec<(u32, u32)> = Vec::new();
    let mut given = sake_ordered::BTreeSet::new();
    for step in 0..200u32 {
        let place = if step % 3 == 0 { Place::First } else { Place::Last };
        let number = vectored.add(List::Exceptions, place, step).unwrap_or(0);
        assert!(number != 0 && given.insert(number));
        match place {
            Place::First => order.insert(0, (number, step)),
            Place::Last => order.push((number, step)),
        }
        let other = vectored.add(List::Continues, place, step).unwrap_or(0);
        assert!(other != 0 && given.insert(other));
        assert!(!vectored.remove(List::Exceptions, other));
        if step % 5 == 4 {
            let (gone, _) = order.remove(order.len() / 2);
            let rest = order.iter().copied().find(|(number, _)| *number > gone);
            assert!(vectored.remove(List::Exceptions, gone));
            assert!(!vectored.remove(List::Exceptions, gone));
            assert_eq!(vectored.following(List::Exceptions, Some(gone)), rest);
        }
    }
    let mut seen = Vec::new();
    let mut after = None;
    while let Some(entry) = vectored.following(List::Exceptions, after) {
        seen.push(entry);
        after = Some(entry.0);
    }
    assert_eq!(seen, order);
}

proptest! {
    #[test]
    fn following_visits_every_handler_once_in_call_order(places: Vec<bool>) {
        let mut vectored = Vectored::new();
        let mut order: Vec<(u32, u32)> = Vec::new();
        for (handler, first) in (0_u32..).zip(places) {
            let place = if first { Place::First } else { Place::Last };
            let number = vectored.add(List::Continues, place, handler).ok_or_else(|| TestCaseError::fail("番号"))?;
            match place {
                Place::First => order.insert(0, (number, handler)),
                Place::Last => order.push((number, handler)),
            }
        }
        let seen: Vec<(u32, u32)> = core::iter::successors(vectored.following(List::Continues, None), |(number, _)| vectored.following(List::Continues, Some(*number))).collect();
        prop_assert_eq!(seen, order);
    }
}
