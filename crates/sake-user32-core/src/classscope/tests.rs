use proptest::prelude::*;

use super::{Rank, Registration, found};

fn any_registration() -> impl Strategy<Value = Registration> {
    (0u32..3, any::<bool>()).prop_map(|(instance, global)| Registration { instance, global })
}

/// 順に登録して、重なる登録を断った後の表。
fn table(asked: &[Registration]) -> Vec<Registration> {
    let mut table: Vec<Registration> = Vec::new();
    for &new in asked {
        if !table.iter().any(|old| old.blocks(new)) {
            table.push(new);
        }
    }
    table
}

proptest! {
    /// 表には全体の登録が高々一つで、一つのモジュールの全体でない登録も高々一つなので、引く答えは一つに決まる。
    #[test]
    fn a_lookup_has_one_answer(asked in proptest::collection::vec(any_registration(), 0..8), asking in 0u32..3) {
        let table = table(&asked);
        prop_assert!(table.iter().filter(|r| r.global).count() <= 1);
        for instance in 0..3 {
            let locals = table.iter().filter(|r| !r.global && r.instance == instance).count();
            prop_assert!(locals <= 1);
        }
        let candidates: Vec<(Registration, u16)> = table.iter().copied().zip(1u16..).collect();
        let answer = found(&candidates, asking);
        let local = candidates.iter().find(|(r, _)| !r.global && r.instance == asking);
        let global = candidates.iter().find(|(r, _)| r.global);
        prop_assert_eq!(answer, local.or(global).map(|&(_, atom)| atom));
    }

    /// 順は、全体の登録なら Global、同じモジュールの全体でない登録なら Local。
    #[test]
    fn the_rank_follows_the_kind(registration in any_registration(), asking in 0u32..3) {
        let expected = match (registration.global, registration.instance == asking) {
            (true, _) => Some(Rank::Global),
            (false, true) => Some(Rank::Local),
            (false, false) => None,
        };
        prop_assert_eq!(registration.rank(asking), expected);
    }
}
