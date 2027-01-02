//! プロセスグループとセッションの判断。プロセスの表を読むだけで、何も変えない。

use crate::pidns::{Named, View};
use crate::errno::Errno;

/// グループの判断に要る、一つのプロセス (終わって受け取られていないものも)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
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
pub enum Recipient<N = u32> {
    /// 一つのプロセス。
    Process(N),
    /// 呼んだプロセスのグループ。
    OwnGroup,
    /// プロセスグループ。
    Group(N),
    /// 呼んだプロセスと番号 1 の他の全て。
    Everyone,
}

impl Recipient<Named> {
    /// `kill(2)` の番号 `number` が指す相手。
    ///
    /// # 契約
    /// - 後: 正はそのプロセス、0 は自分のグループ、-1 は全て、他の負は符号を反したグループ @test(sake-linux-core groups::tests::numbers_name_recipients)
    #[must_use]
    pub const fn numbered(number: u32) -> Recipient<Named> {
        match number.cast_signed() {
            0 => Recipient::OwnGroup,
            -1 => Recipient::Everyone,
            signed if signed > 0 => Recipient::Process(Named::new(number)),
            signed => Recipient::Group(Named::new(signed.unsigned_abs())),
        }
    }

    /// `view` の名前空間の番号を訳した相手。指すものが無ければ `None`。
    ///
    /// # 契約
    /// - 後: 番号の無い相手はそのまま @test(sake-linux-core groups::tests::numbers_name_recipients)
    #[must_use]
    pub fn seen(self, view: View<'_>) -> Option<Recipient> {
        match self {
            Recipient::Process(named) => view.global(named).map(Recipient::Process),
            Recipient::Group(named) => view.global(named).map(Recipient::Group),
            Recipient::OwnGroup => Some(Recipient::OwnGroup),
            Recipient::Everyone => Some(Recipient::Everyone),
        }
    }
}

/// `wait4(2)` の待つ子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted<N = u32> {
    /// どの子でも。
    Any,
    /// その番号の子。
    Child(N),
    /// 待つプロセスのグループの子。
    OwnGroup,
    /// そのグループの子。
    Group(N),
}

/// 子を待つプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiter {
    /// 番号。
    pub process: u32,
    /// プロセスグループ。
    pub group: u32,
}

impl Wanted<Named> {
    /// `wait4(2)` の番号 `number` が指す子。
    ///
    /// # 契約
    /// - 拒む: 符号を反せないグループの番号なら ESRCH
    /// - 後: 正はその子、0 は自分のグループ、-1 はどの子でも、他の負は符号を反したグループ @test(sake-linux-core groups::tests::numbers_name_children)
    pub const fn numbered(number: u32) -> Result<Wanted<Named>, Errno> {
        match number.cast_signed() {
            -1 => Ok(Wanted::Any),
            0 => Ok(Wanted::OwnGroup),
            i32::MIN => Err(Errno::NoProcess),
            signed if signed > 0 => Ok(Wanted::Child(Named::new(number))),
            signed => Ok(Wanted::Group(Named::new(signed.unsigned_abs()))),
        }
    }

    /// `view` の名前空間の番号を訳した子。指すものが無ければ `None`。
    ///
    /// # 契約
    /// - 後: 番号の無い子はそのまま @test(sake-linux-core groups::tests::numbers_name_children)
    #[must_use]
    pub fn seen(self, view: View<'_>) -> Option<Wanted> {
        match self {
            Wanted::Child(named) => view.global(named).map(Wanted::Child),
            Wanted::Group(named) => view.global(named).map(Wanted::Group),
            Wanted::Any => Some(Wanted::Any),
            Wanted::OwnGroup => Some(Wanted::OwnGroup),
        }
    }
}

impl Wanted {

    /// `waiter` の待つ子に、`member` が当たるか。
    ///
    /// # 契約
    /// - 後: `waiter` の子のうち、指すもの @test(sake-linux-core groups::tests::waited_children_are_children)
    #[must_use]
    pub const fn covers(self, member: &Member, waiter: Waiter) -> bool {
        member.parent == waiter.process && self.names(member, waiter)
    }

    /// `waiter` が待つとき、`member` を指すか。親子は問わない (追っている相手も待てる)。
    ///
    /// # 契約
    /// - 後: 番号かグループが合うものを指す @test(sake-linux-core groups::tests::waited_children_are_children)
    #[must_use]
    pub const fn names(self, member: &Member, waiter: Waiter) -> bool {
        match self {
            Wanted::Any => true,
            Wanted::Child(only) => only == member.process,
            Wanted::OwnGroup => member.group == waiter.group,
            Wanted::Group(wanted) => member.group == wanted,
        }
    }
}

fn find(members: &[Member], process: u32) -> Option<&Member> {
    members.iter().find(|member| member.process == process)
}

/// グループ (か全て) を指す `recipient` に入るプロセス。`caller` は呼んだプロセス。
///
/// # 契約
/// - 後: グループの全員か、呼んだプロセスと番号 1 の他の全て。`Process` はそのプロセス @test(sake-linux-core groups::tests::what_holds_after_any_changes)
#[must_use]
pub fn recipients(members: &[Member], caller: u32, recipient: Recipient) -> Vec<u32> {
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

/// グループ `group` が親の居ないグループか。`members` は終わっていないプロセスと、実行の外の親。
///
/// # 契約
/// - 後: 中のどのプロセスの親も、同じセッションの別のグループに居なければ真。番号 1 の子は親を持たない @test(sake-linux-core groups::tests::orphaned_groups_have_no_outside_parent)
#[must_use]
pub fn orphaned(members: &[Member], group: u32) -> bool {
    for member in members {
        if member.group != group || member.parent == 1 {
            continue;
        }
        for parent in members {
            if parent.process == member.parent && parent.group != group && parent.session == member.session {
                return false;
            }
        }
    }
    true
}

/// `setpgid(2)` の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joining {
    /// 呼んだプロセス。
    pub caller: u32,
    /// 入れるプロセス。0 は呼んだプロセス。
    pub process: u32,
    /// 入る先のグループ。0 は入れるプロセスの番号。`None` は呼んだ側の名前空間に無い番号。
    pub group: Option<u32>,
}

/// `setpgid(2)`: プロセスをグループに入れる。
///
/// # 契約
/// - 拒む: 負のグループは EINVAL、自分でも子でもないプロセスは ESRCH、別のセッションの子・セッションの長・同じセッションに無いグループは EPERM、実行するファイルを入れ替えた子は EACCES
/// - 後: 入れるプロセスと、そのグループ。0 は、プロセスなら自分、グループならそのプロセスの番号 @test(groups_behave_like_linux) @test(sake-linux-core groups::tests::what_holds_after_any_changes)
pub fn join(members: &[Member], Joining { caller, process, group }: Joining) -> Result<(u32, u32), Errno> {
    let process = if process == 0 { caller } else { process };
    let group = group.map(|group| if group == 0 { process } else { group });
    if group.is_some_and(|group| group.cast_signed() < 0) {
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
    let Some(group) = group else { return Err(Errno::NotPermitted) };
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
/// - 後: 新しいセッションとグループの番号 (呼んだプロセスの番号) @test(groups_behave_like_linux) @test(sake-linux-core groups::tests::what_holds_after_any_changes)
pub fn lead(members: &[Member], caller: u32) -> Result<u32, Errno> {
    if members.iter().any(|member| member.group == caller) { Err(Errno::NotPermitted) } else { Ok(caller) }
}

#[cfg(test)]
mod tests;
