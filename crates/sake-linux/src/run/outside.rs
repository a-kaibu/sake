//! 実行の外に居るプロセス。

use sake_linux_core::priority::{Holder, Niceness};
use sake_linux_core::ioprio::IoPriority;

use crate::groups::Member;
use crate::stack::Identity;

/// 始めのプロセスの親を、グループの判断に現れる一つのプロセスにする。始めのプロセスがグループ (セッション) の長なら、親は別のグループに居る。
pub(super) const fn outer(first: Identity) -> Member {
    let process = first.parent;
    let group = if first.process_group == first.process { process } else { first.process_group };
    let session = if first.session == first.process { process } else { first.session };
    Member { process, parent: 0, group, session, executed: true }
}

/// 始めのプロセスより前から居る二つ。番号 1 は root の init で、始めの親は始めのプロセスと同じ利用者が持つ。
pub(super) fn outsiders(first: Identity) -> [Holder; 2] {
    let parent = outer(first);
    [
        Holder { process: 1, group: 1, user: 0, niceness: Niceness::default(), io: IoPriority::default() },
        Holder { process: parent.process, group: parent.group, user: first.user, niceness: Niceness::default(), io: IoPriority::default() },
    ]
}
