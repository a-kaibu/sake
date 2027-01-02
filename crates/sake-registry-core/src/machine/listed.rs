//! Software\\Classes の子の名前の表 (CI の Windows 実機で列挙した名前を大文字にして、単位の順に並べたもの)。

#[cfg(test)]
mod tests;

use sake_kernel32_core::handles::key::KeyId;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use crate::tree::{Known, Registry};

/// 子の名前の表を持つキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Listed {
    /// HKEY_CURRENT_USER\\Software\\Classes
    UserClasses,
    /// HKEY_LOCAL_MACHINE\\Software\\Classes
    MachineClasses,
}

impl Listed {
    /// 一行に一つの名前を並べた表。
    const fn table(self) -> &'static str {
        match self {
            Listed::UserClasses => include_str!("classes_user.txt"),
            Listed::MachineClasses => include_str!("classes_machine.txt"),
        }
    }

    /// 表に、大文字にした名前 `name` があるか。
    ///
    /// # 契約
    /// - 後: 表のどれかの行と同じ名前なら `true` @test(every_listed_name_is_held)
    pub(crate) fn holds(self, name: &[u16]) -> bool {
        let mut rest = self.table().as_bytes();
        // 残りの真ん中を含む行と比べて、前か後ろの行だけを残す。
        while !rest.is_empty() {
            let (before, after) = rest.split_at(rest.len() / 2);
            let start = before.iter().rposition(|byte| *byte == b'\n').map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
            let end = after.iter().position(|byte| *byte == b'\n').map(|at| before.len().saturating_add(at)).absent(Absent::NotFound, rest.len());
            let (Some(above), Some(line), below) = (rest.get(..start), rest.get(start..end), rest.get(end.saturating_add(1)..)) else { return false };
            match name.iter().copied().cmp(line.iter().map(|byte| u16::from(*byte))) {
                std::cmp::Ordering::Equal => return true,
                std::cmp::Ordering::Less => rest = above,
                std::cmp::Ordering::Greater => rest = below.absent_default(Absent::PastEnd),
            }
        }
        false
    }
}

impl Registry {
    /// `parent` の子 `name` を、子の名前の表 `list` を持つキーにする (無ければ足す)。
    pub(crate) fn list(&mut self, parent: KeyId, name: &[u16], list: Listed) {
        match self.child(parent, name) {
            Some(id) => {
                if let Some(node) = self.node_mut(id) {
                    node.known = Known::Listed(list);
                }
            }
            None => {
                self.add(parent, name, Known::Listed(list));
            }
        }
    }
}
