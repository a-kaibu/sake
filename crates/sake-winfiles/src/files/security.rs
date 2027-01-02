//! ファイルとフォルダーの記述子の表。
//!
//! 持つのは、ゲストが付けたか移したものの記述子だけである。他は親のものから受け継いで作る ([`Record::born`])。

use sake_advapi32_core::account::{Account, USER_NAME};
use sake_advapi32_core::inherit::{Node, Owners, Record};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use sake_host::FoldedPath;

/// 道筋ごとの記述子。
#[derive(Debug, Default, Save)]
pub(super) struct Securities(BTreeMap<FoldedPath, Record>);

/// 作った者の SID。利用者と、その基の組「None」。
fn creator() -> Option<(Vec<u8>, Vec<u8>)> {
    Some((Account::by_name(USER_NAME)?.sid(), Account::by_name("None")?.sid()))
}

/// `under` の下 (自身を含めない) の道筋か。
fn below(path: &FoldedPath, under: &FoldedPath) -> bool {
    path.parts().len() > under.parts().len() && path.parts().starts_with(under.parts())
}

impl Securities {
    /// 一つも持たないか。
    pub(super) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `path` か上のどれかの記述子を持つか。持たなければ、根から受け継いだままである。
    pub(super) fn governed(&self, path: &FoldedPath) -> bool {
        !self.is_empty() && (self.0.contains_key(path) || path.parent().is_some_and(|parent| self.governed(&parent)))
    }

    /// `path` の記述子。`node` は `path` の種類。
    ///
    /// # 契約
    /// - 拒む: 受け継ぐ中身を測っていないもの ([`Record::born`]) は `None`
    pub(super) fn of(&self, path: &FoldedPath, node: Node) -> Option<Record> {
        if let Some(record) = self.0.get(path) {
            return Some(record.clone());
        }
        let (owner, group) = creator()?;
        let owners = Owners { owner: &owner, group: &group };
        match path.parent() {
            Some(parent) => Record::born(&self.of(&parent, Node::Folder)?, node, owners),
            None => Some(Record::root(owners)),
        }
    }

    /// `path` に `record` を置き、下の持っている記述子に受け継がせ直す。
    ///
    /// # 契約
    /// - 拒む: 下のどれかの中身を測っていなければ偽 (何も変えない)
    pub(super) fn set(&mut self, path: &FoldedPath, record: Record) -> bool {
        let mut next = Securities(self.0.clone());
        next.0.insert(path.clone(), record);
        // 道筋の順は、親が子より先になる。
        let mut under = Vec::new();
        for other in next.0.keys() {
            if below(other, path) {
                under.push(other.clone());
            }
        }
        for child in under {
            let Some(repropagated) = next.0.get(&child).and_then(|record| {
                let above = child.parent()?;
                record.repropagated(&self.of(&above, Node::Folder)?, &next.of(&above, Node::Folder)?)
            }) else {
                return false;
            };
            next.0.insert(child, repropagated);
        }
        *self = next;
        true
    }

    /// `path` に `record` を置くが、下の記述子は変えない (SetFileSecurity)。既に在る下のもの `existing` は、置く前の記述子を持つ。
    ///
    /// # 契約
    /// - 拒む: `existing` のどれかの中身を測っていなければ偽 (何も変えない)
    pub(super) fn place(&mut self, path: &FoldedPath, record: Record, existing: &[(FoldedPath, Node)]) -> bool {
        let mut kept = Vec::new();
        for (child, node) in existing {
            let Some(record) = self.of(child, *node) else {
                return false;
            };
            kept.push((child.clone(), record));
        }
        self.0.extend(kept);
        self.0.insert(path.clone(), record);
        true
    }

    /// `path` の今の記述子を持ち、移しても変わらないようにする。一つも持たなければ、どこでも同じなので持たない。
    pub(super) fn pin(&mut self, path: &FoldedPath, node: Node) {
        if self.is_empty() || self.0.contains_key(path) {
            return;
        }
        if let Some(record) = self.of(path, node) {
            self.0.insert(path.clone(), record);
        }
    }

    /// `from` とその下の記述子を `to` の下へ移し、`to` の前のものを忘れる。
    pub(super) fn renamed(&mut self, from: &FoldedPath, to: &FoldedPath) {
        let mut moved = BTreeMap::new();
        for (path, record) in std::mem::take(&mut self.0) {
            if path != *to && !below(&path, to) {
                moved.insert(path.rebased(from, to).absent(Absent::Declined, path), record);
            }
        }
        self.0 = moved;
    }

    /// `path` の記述子を忘れる。
    pub(super) fn removed(&mut self, path: &FoldedPath) {
        self.0.remove(path);
    }
}
