use proptest::prelude::*;

use crate::inet::{ANY, Claim, Endpoint, Group, Ports, Right, Transport};

fn claim(port: u16, owner: u32) -> Claim {
    Claim { transport: Transport::Stream, wanted: Endpoint { address: ANY, port }, reuse: false, group: Group::Joined { owner } }
}

proptest! {
    #[test]
    fn only_one_owner_shares(mine in 0u32..4, theirs in 0u32..4) {
        let (a, b) = (Group::Joined { owner: mine }, Group::Joined { owner: theirs });
        prop_assert_eq!(a.shares(b), mine == theirs);
        prop_assert!(!a.shares(Group::Alone) && !Group::Alone.shares(b) && !Group::Alone.shares(Group::Alone));
    }

    #[test]
    fn a_group_spreads_over_its_members(port in 1024u16..2000, members in 1u64..6, sent in any::<u16>(), owner in 0u32..3) {
        let mut ports = Ports::new();
        for id in 1..=members {
            prop_assert_eq!(ports.bind(id, claim(port, owner), Right::Ordinary), Ok(()));
            prop_assert_eq!(ports.listening(id), Ok(()));
        }
        let from = Endpoint { address: ANY, port: sent };
        // 小さなモデル: 番号の順の一覧を、送り元の port で回して選ぶ。
        let list: Vec<u64> = (1..=members).collect();
        let expected = list.iter().cycle().nth(usize::from(sent)).copied();
        prop_assert_eq!(Some(ports.spread(1, from, |_| true)), expected);
        prop_assert_eq!(ports.spread(1, from, |_| false), 1);
        // 組の違う利用者は持てない。
        prop_assert!(ports.bind(members.saturating_add(1), claim(port, owner.saturating_add(1)), Right::Ordinary).is_err());
    }
}
