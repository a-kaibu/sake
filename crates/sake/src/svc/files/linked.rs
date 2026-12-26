//! 同じ中身を指す名前 (ハードリンク) の組と、中身ごとの表の鍵。
//!
//! 組の名前の一つを代表にし、中身ごとの状態 (長さ・属性・時刻・共有・錠) は代表の道筋の鍵 ([`Subject`]) で持つ。鍵はこの
//! モジュールの [`Linked::subject`] だけが作るので、名前のままの道筋で中身の表を引く誤りは型で書けない。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::host::FoldedPath;

/// 中身の鍵 (組の代表の道筋。組の無い名前はそれ自身)。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub(super) struct Subject(FoldedPath);

impl Subject {
    /// 代表の道筋 (時刻の表は道筋で持つ)。
    pub(super) const fn path(&self) -> &FoldedPath {
        &self.0
    }
}

/// 中身の鍵の移り変わり (代表の名前が無くなったか移った)。
pub(super) struct Moved {
    /// 前の鍵。
    pub(super) from: Subject,
    /// 後の鍵。
    pub(super) to: Subject,
}

/// 組に入っている名前と、その代表。組に入る名前は二つ以上の組のものだけ。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub(super) struct Linked(BTreeMap<FoldedPath, FoldedPath>);

impl Linked {
    /// `name` の中身の鍵。
    pub(super) fn subject(&self, name: &FoldedPath) -> Subject {
        Subject(self.0.get(name).absent(Absent::PastEnd, name).clone())
    }

    /// `name` が他の名前と中身を共にするか。
    pub(super) fn contains(&self, name: &FoldedPath) -> bool {
        self.0.contains_key(name)
    }

    /// `existing` の組に `name` を足す。
    pub(super) fn join(&mut self, existing: &FoldedPath, name: FoldedPath) {
        let head = self.subject(existing).0;
        self.0.insert(existing.clone(), head.clone());
        self.0.insert(name, head);
    }

    /// `name` を組から抜く。代表が抜けたら残りの初めの名前を代表にして、鍵の移り変わりを返す。一つだけになった組は解く。
    pub(super) fn leave(&mut self, name: &FoldedPath) -> Option<Moved> {
        let head = self.0.remove(name)?;
        let mut rest = Vec::new();
        for (member, other) in &self.0 {
            if *other == head {
                rest.push(member.clone());
            }
        }
        let next = if head == *name { rest.first()?.clone() } else { head.clone() };
        for member in &rest {
            if rest.len() > 1 {
                self.0.insert(member.clone(), next.clone());
            } else {
                self.0.remove(member);
            }
        }
        (next != head).then_some(Moved { from: Subject(head), to: Subject(next) })
    }

    /// `from` とその下の名前を `to` の下へ付け替える。
    pub(super) fn rebase(&mut self, from: &FoldedPath, to: &FoldedPath) {
        let moved = |path: FoldedPath| path.rebased(from, to).absent(Absent::Declined, path);
        self.0 = std::mem::take(&mut self.0).into_iter().map(|(name, head)| (moved(name), moved(head))).collect();
    }

    /// 鍵の道筋を付け替える。
    pub(super) fn rebased(subject: Subject, from: &FoldedPath, to: &FoldedPath) -> Subject {
        Subject(subject.0.rebased(from, to).absent(Absent::Declined, subject.0))
    }
}
