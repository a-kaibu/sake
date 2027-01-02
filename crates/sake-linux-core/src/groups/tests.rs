//! グループとセッションの判断の性質。

use sake_ordered::BTreeMap;

use proptest::prelude::*;

use super::*;
use crate::pidns::{Named, Spaces};

#[test]
fn orphaned_groups_have_no_outside_parent() {
    let member = |process, parent, group, session| Member { process, parent, group, session, executed: false };
    // 別のグループの親が同じセッションに居れば、親が居る。
    assert!(!orphaned(&[member(1, 0, 1, 1), member(2, 0, 2, 2), member(3, 2, 3, 2)], 3));
    // 親が同じグループか、別のセッションか、番号 1 なら、親が居ない。
    assert!(orphaned(&[member(2, 0, 2, 2), member(3, 2, 2, 2)], 2));
    assert!(orphaned(&[member(2, 0, 2, 2), member(3, 2, 3, 3)], 3));
    assert!(orphaned(&[member(1, 0, 1, 2), member(3, 1, 3, 2)], 3));
}

#[test]
fn numbers_name_recipients() {
    assert_eq!(Recipient::numbered(7), Recipient::Process(Named::new(7)));
    assert_eq!(Recipient::numbered(0), Recipient::<Named>::OwnGroup);
    assert_eq!(Recipient::numbered(u32::MAX), Recipient::<Named>::Everyone);
    assert_eq!(Recipient::numbered(7_u32.wrapping_neg()), Recipient::Group(Named::new(7)));
    assert_eq!(Recipient::numbered(1 << 31), Recipient::Group(Named::new(1 << 31)));
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Fork(usize),
    Execute(usize),
    Join(usize, usize, usize),
    Lead(usize),
}

fn change() -> impl Strategy<Value = Change> {
    prop_oneof![
        (0..8_usize).prop_map(Change::Fork),
        (0..8_usize).prop_map(Change::Execute),
        (0..8_usize, 0..9_usize, 0..9_usize).prop_map(|(a, b, c)| Change::Join(a, b, c)),
        (0..8_usize).prop_map(Change::Lead),
    ]
}

/// グループは一つのセッションの中にあり、セッションの長はその番号のグループに居る。
fn check(members: &[Member]) {
    let mut sessions = BTreeMap::new();
    for member in members {
        assert_eq!(*sessions.entry(member.group).or_insert(member.session), member.session, "グループがセッションをまたぐ: {members:?}");
        if member.process == member.session {
            assert_eq!(member.group, member.process, "セッションの長はグループを移れない: {members:?}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn what_holds_after_any_changes(changes in prop::collection::vec(change(), 0..40)) {
        // (番号 2 の親の、番号 3 の始めのプロセス)
        let mut members = vec![
            Member { process: 2, parent: 0, group: 2, session: 2, executed: true },
            Member { process: 3, parent: 2, group: 2, session: 2, executed: true },
        ];
        let pick = |members: &[Member], at: usize| members.get(at.checked_rem(members.len()).unwrap_or(0)).map_or(0, |member| member.process);
        for change in changes {
            match change {
                Change::Fork(at) => {
                    let parent = members.iter().find(|member| member.process == pick(&members, at)).copied();
                    if let Some(parent) = parent && members.len() < 8 {
                        let process = members.iter().map(|member| member.process).max().unwrap_or(3).saturating_add(1);
                        members.push(Member { process, parent: parent.process, executed: false, ..parent });
                    }
                }
                Change::Execute(at) => {
                    let target = pick(&members, at);
                    for member in members.iter_mut().filter(|member| member.process == target) {
                        member.executed = true;
                    }
                }
                Change::Join(caller, process, group) => {
                    let caller = pick(&members, caller);
                    // (8 は、どのプロセスでもない番号と 0)
                    let process = if process == 8 { 0 } else { pick(&members, process) };
                    let group = if group == 8 { 0 } else { pick(&members, group) };
                    if let Ok((moved, group)) = join(&members, Joining { caller, process, group: Some(group) }) {
                        for member in members.iter_mut().filter(|member| member.process == moved) {
                            prop_assert!(member.process == caller || member.parent == caller && !member.executed);
                            member.group = group;
                        }
                    }
                }
                Change::Lead(at) => {
                    let caller = pick(&members, at);
                    if let Ok(number) = lead(&members, caller) {
                        for member in members.iter_mut().filter(|member| member.process == caller) {
                            (member.group, member.session) = (number, number);
                        }
                        // (新しいセッションには、親の居る別のグループが無い)
                        prop_assert!(orphaned(&members, number));
                    }
                }
            }
            check(&members);
            for member in &members {
                let own = recipients(&members, member.process, Recipient::OwnGroup);
                prop_assert!(own.contains(&member.process));
                let beside = members.iter().any(|parent| parent.process == member.parent && parent.group != member.group && parent.session == member.session);
                prop_assert!(!(beside && orphaned(&members, member.group)));
                prop_assert_eq!(own, recipients(&members, member.process, Recipient::Group(member.group)));
                prop_assert!(!recipients(&members, member.process, Recipient::Everyone).contains(&member.process));
            }
        }
    }
}

#[test]
fn numbers_name_children() {
    assert_eq!(Wanted::numbered(7), Ok(Wanted::Child(Named::new(7))));
    assert_eq!(Wanted::numbered(0), Ok(Wanted::<Named>::OwnGroup));
    assert_eq!(Wanted::numbered(u32::MAX), Ok(Wanted::<Named>::Any));
    assert_eq!(Wanted::numbered(7_u32.wrapping_neg()), Ok(Wanted::Group(Named::new(7))));
    assert_eq!(Wanted::numbered(1 << 31), Err(Errno::NoProcess));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn waited_children_are_children(process in 1..6_u32, parent in 1..6_u32, group in 1..6_u32, waiter in 1..6_u32, own in 1..6_u32, number in prop_oneof![-6..6_i32, any::<i32>()]) {
        let member = Member { process, parent, group, session: 1, executed: false };
        if let Ok(Some(wanted)) = Wanted::numbered(number.cast_unsigned()).map(|wanted| wanted.seen(Spaces::default().view(1))) {
            let expected = parent == waiter
                && match number {
                    -1 => true,
                    0 => group == own,
                    pid if pid > 0 => pid.cast_unsigned() == process,
                    negative => negative.unsigned_abs() == group,
                };
            let waiting = Waiter { process: waiter, group: own };
            prop_assert_eq!(wanted.covers(&member, waiting), expected);
            prop_assert_eq!(wanted.covers(&member, waiting), parent == waiter && wanted.names(&member, waiting));
        }
    }
}

#[test]
fn a_negative_group_is_invalid() {
    let members = [Member { process: 3, parent: 2, group: 2, session: 2, executed: true }];
    assert_eq!(join(&members, Joining { caller: 3, process: 0, group: Some(u32::MAX) }), Err(Errno::Invalid));
    assert_eq!(join(&members, Joining { caller: 3, process: 0, group: Some(1 << 31) }), Err(Errno::Invalid));
}

#[test]
fn everyone_leaves_out_the_caller_and_the_first_process() {
    let members = [1, 3, 4].map(|process| Member { process, parent: 0, group: process, session: process, executed: true });
    assert_eq!(recipients(&members, 3, Recipient::Everyone), [4]);
}
