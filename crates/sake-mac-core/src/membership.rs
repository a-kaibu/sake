//! プロセスの組とセッション (`getpgid`・`getsid`)。始めのプロセスは自分の組とセッションの長で、子は親のものを継ぐ。

/// 一つのプロセスの属する所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// プロセスの番号。
    pub pid: u32,
    /// プロセスの組。
    pub group: u32,
    /// セッション。
    pub session: u32,
}

/// 聞かれた番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// `getpgid`
    Group,
    /// `getsid`
    Session,
}

/// `pid` (0 は呼んだもの) の組かセッション。そのプロセスが居なければ `None`。
///
/// # 契約
/// - 後: 呼んだものと `others` の中の `pid` のもの @test(a_process_is_found_by_its_number)
#[must_use]
pub fn answer(asked: Asked, pid: u32, own: Member, others: &[Member]) -> Option<u32> {
    let member = if pid == 0 || pid == own.pid { Some(own) } else { others.iter().copied().find(|member| member.pid == pid) }?;
    Some(match asked {
        Asked::Group => member.group,
        Asked::Session => member.session,
    })
}

/// システムコールの番号 `number` (BSD の種類の印の付いた RAX の値) が、他のプロセスの属する所を聞くものか。
#[must_use]
pub const fn asks(number: u64) -> bool {
    matches!(number, 0x200_0097 | 0x200_0136)
}

#[cfg(test)]
mod tests;
