//! 自動のラジオボタンを押したときに印を外す、同じ組の子。

/// ダイアログの子の、組の見方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// WS_GROUP で組を始めるか。
    pub starts: bool,
    /// 印を外しに行けるか (見えて使える)。
    pub reachable: bool,
}

/// 子の順の `members` の `at` 番目と同じ組の、行ける他の子の番号。
///
/// # 契約
/// - 拒む: `at` が子の数以上なら空 @test(peers_stay_inside_the_group)
/// - 後: `at` の次から組の終わりまで、続けて組の始め (WS_GROUP の子か最初の子) から `at` の手前までの順 @test(peers_stay_inside_the_group) @test(sake::guests radio::the_default_host_matches_windows)
#[must_use]
pub fn peers(members: &[Member], at: usize) -> Vec<usize> {
    let mut start = 0;
    let mut end = members.len();
    for (index, member) in members.iter().enumerate() {
        if member.starts && index <= at {
            start = index;
        }
        if member.starts && index > at && index < end {
            end = index;
        }
    }
    if at >= members.len() {
        return Vec::new();
    }
    let after = at.saturating_add(1)..end;
    after.chain(start..at).filter(|index| members.get(*index).is_some_and(|member| member.reachable)).collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

    use super::{Member, peers};

    proptest! {
        #[test]
        fn peers_stay_inside_the_group(flags in proptest::collection::vec(any::<(bool, bool)>(), 0..12), at in 0usize..14) {
            let members: Vec<Member> = flags.iter().map(|&(starts, reachable)| Member { starts, reachable }).collect();
            let found = peers(&members, at);
            prop_assert!(at < members.len() || found.is_empty());
            for &peer in &found {
                prop_assert!(peer != at && members[peer].reachable);
                let (low, high) = (peer.min(at), peer.max(at));
                prop_assert!(members[low.saturating_add(1)..=high].iter().all(|member| !member.starts));
            }
            if at < members.len() {
                let same = |other: usize| other != at && members[other].reachable && members[other.min(at).saturating_add(1)..=other.max(at)].iter().all(|member| !member.starts);
                prop_assert_eq!(found.len(), (0..members.len()).filter(|&other| same(other)).count());
            }
        }
    }
}
