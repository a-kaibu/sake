use proptest::prelude::*;

use super::*;

const KINDS: [Kind; 8] = [Kind::Cgroup, Kind::Ipc, Kind::Mount, Kind::Network, Kind::Pid, Kind::Time, Kind::User, Kind::Uts];

/// 実機の答え: 種類ごとの `NS_GET_NSTYPE`・`NS_GET_USERNS`・`NS_GET_PARENT`・`NS_GET_OWNER_UID`。
fn measured(kind: Kind, related: Relation) -> [Result<Reply, Errno>; 4] {
    let flag = match kind {
        Kind::Cgroup => 0x0200_0000,
        Kind::Ipc => 0x0800_0000,
        Kind::Mount => 0x2_0000,
        Kind::Network => 0x4000_0000,
        Kind::Pid => 0x2000_0000,
        Kind::Time => 0x80,
        Kind::User => 0x1000_0000,
        Kind::Uts => 0x0400_0000,
    };
    let denied = Err(Errno::NotPermitted);
    let invalid = Err(Errno::Invalid);
    let seen = if related.visible { Ok(Reply::OpenOwner) } else { denied };
    let (owner, parent, user) = match kind {
        Kind::User => (seen, seen, Ok(Reply::WriteUser(related.owner_user))),
        Kind::Pid => (seen, related.parent_pids.map_or(denied, |parent| Ok(Reply::OpenPids(parent))), invalid),
        Kind::Cgroup | Kind::Ipc | Kind::Mount | Kind::Network | Kind::Time | Kind::Uts => (seen, invalid, invalid),
    };
    [Ok(Reply::Value(flag)), owner, parent, user]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn each_kind_answers_as_linux_did(kind in proptest::sample::select(KINDS.to_vec()), visible: bool, owner_user: u32, parent_pids in proptest::option::of(prop_oneof![Just(PidSpace::Initial), any::<u32>().prop_map(PidSpace::Made)])) {
        let related = Relation { visible, owner_user, parent_pids };
        let wanted = measured(kind, related);
        let queries = [Query::Kind, Query::Owner, Query::Parent, Query::OwnerUser];
        for (query, wanted) in queries.into_iter().zip(wanted) {
            prop_assert_eq!(answer(query, kind, related), wanted);
        }
    }

    #[test]
    fn only_four_commands_ask(command in prop_oneof![0xB6F0_u32..0xB720, any::<u32>()]) {
        prop_assert_eq!(query(command).is_some(), (0xB701..=0xB704).contains(&command));
    }
}
