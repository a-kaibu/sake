//! プロセスグループとセッションの判断。プロセスの表を読むだけで、何も変えない。

use crate::errno::Errno;

/// グループの判断に要る、一つのプロセス (終わって受け取られていないものも)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Member {
    /// プロセスの番号。
    pub process: u32,
    /// 親の番号。
    pub parent: u32,
    /// プロセスグループの番号。
    pub group: u32,
    /// セッションの番号。
    pub session: u32,
    /// 写されてから、実行するファイルを入れ替えたか。
    pub executed: bool,
}

/// `kill` の番号が指す相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Recipient {
    /// 一つのプロセス。
    Process(u32),
    /// 呼んだプロセスのグループ。
    OwnGroup,
    /// プロセスグループ。
    Group(u32),
    /// 呼んだプロセスと番号 1 の他の全て。
    Everyone,
}

impl Recipient {
    /// `kill(2)` の番号 `number` が指す相手。
    ///
    /// # 契約
    /// - 後: 正はそのプロセス、0 は自分のグループ、-1 は全て、他の負は符号を反したグループ @test(sake-linux groups::tests::numbers_name_recipients)
    pub(crate) const fn numbered(number: u32) -> Recipient {
        match number.cast_signed() {
            0 => Recipient::OwnGroup,
            -1 => Recipient::Everyone,
            signed if signed > 0 => Recipient::Process(number),
            signed => Recipient::Group(signed.unsigned_abs()),
        }
    }
}

fn find(members: &[Member], process: u32) -> Option<&Member> {
    members.iter().find(|member| member.process == process)
}

/// グループ (か全て) を指す `recipient` に入るプロセス。`caller` は呼んだプロセス。
///
/// # 契約
/// - 後: グループの全員か、呼んだプロセスと番号 1 の他の全て。`Process` はそのプロセス @test(sake-linux groups::tests::what_holds_after_any_changes)
pub(crate) fn recipients(members: &[Member], caller: u32, recipient: Recipient) -> Vec<u32> {
    let own = find(members, caller).map(|member| member.group);
    let mut chosen = Vec::new();
    for member in members {
        let included = match recipient {
            Recipient::Process(process) => member.process == process,
            Recipient::OwnGroup => Some(member.group) == own,
            Recipient::Group(group) => member.group == group,
            Recipient::Everyone => member.process != caller && member.process != 1,
        };
        if included {
            chosen.push(member.process);
        }
    }
    chosen
}

/// `setpgid(2)`: `caller` が、番号 `process` のプロセスをグループ `group` に入れる。
///
/// # 契約
/// - 拒む: 負のグループは EINVAL、自分でも子でもないプロセスは ESRCH、別のセッションの子・セッションの長・同じセッションに無いグループは EPERM、実行するファイルを入れ替えた子は EACCES
/// - 後: 入れるプロセスと、そのグループ。0 は、プロセスなら自分、グループならそのプロセスの番号 @test(groups_behave_like_linux) @test(sake-linux groups::tests::what_holds_after_any_changes)
pub(crate) fn join(members: &[Member], caller: u32, process: u32, group: u32) -> Result<(u32, u32), Errno> {
    let process = if process == 0 { caller } else { process };
    let group = if group == 0 { process } else { group };
    if group.cast_signed() < 0 {
        return Err(Errno::Invalid);
    }
    let me = find(members, caller).ok_or(Errno::NoProcess)?;
    let moved = find(members, process).ok_or(Errno::NoProcess)?;
    if moved.parent == caller {
        if moved.session != me.session {
            return Err(Errno::NotPermitted);
        }
        if moved.executed {
            return Err(Errno::Access);
        }
    } else if process != caller {
        return Err(Errno::NoProcess);
    }
    let there = |member: &Member| member.group == group && member.session == me.session;
    if moved.session == process || group != process && !members.iter().any(there) {
        return Err(Errno::NotPermitted);
    }
    Ok((process, group))
}

/// `setsid(2)`: `caller` が新しいセッションを作れるか。
///
/// # 契約
/// - 拒む: 番号が `caller` のグループがあれば EPERM
/// - 後: 新しいセッションとグループの番号 (呼んだプロセスの番号) @test(groups_behave_like_linux) @test(sake-linux groups::tests::what_holds_after_any_changes)
pub(crate) fn lead(members: &[Member], caller: u32) -> Result<u32, Errno> {
    if members.iter().any(|member| member.group == caller) { Err(Errno::NotPermitted) } else { Ok(caller) }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use proptest::prelude::*;

    use super::*;

    #[test]
    fn numbers_name_recipients() {
        assert_eq!(Recipient::numbered(7), Recipient::Process(7));
        assert_eq!(Recipient::numbered(0), Recipient::OwnGroup);
        assert_eq!(Recipient::numbered(u32::MAX), Recipient::Everyone);
        assert_eq!(Recipient::numbered(7_u32.wrapping_neg()), Recipient::Group(7));
        assert_eq!(Recipient::numbered(1 << 31), Recipient::Group(1 << 31));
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
                        if let Ok((moved, group)) = join(&members, caller, process, group) {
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
                        }
                    }
                }
                check(&members);
                for member in &members {
                    let own = recipients(&members, member.process, Recipient::OwnGroup);
                    prop_assert!(own.contains(&member.process));
                    prop_assert_eq!(own, recipients(&members, member.process, Recipient::Group(member.group)));
                    prop_assert!(!recipients(&members, member.process, Recipient::Everyone).contains(&member.process));
                }
            }
        }
    }
}
