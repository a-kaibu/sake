//! 同じ中身を指す名前 (ハードリンク) の組と、中身ごとの表の鍵。
//!
//! 組の名前の一つを代表にし、中身ごとの状態 (長さ・属性・時刻・共有・錠) は代表の道筋の鍵 ([`Subject`]) で持つ。鍵はこの
//! モジュールの [`Linked::subject`] だけが作るので、名前のままの道筋で中身の表を引く誤りは型で書けない。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;

use sake_host::FoldedPath;

/// 中身の鍵 (組の代表の道筋。組の無い名前はそれ自身)。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub(super) struct Subject(FoldedPath);

/// 鍵の表は道筋を借りたまま引ける (並びは中の道筋と同じ)。
impl core::borrow::Borrow<FoldedPath> for Subject {
    fn borrow(&self) -> &FoldedPath {
        &self.0
    }
}

impl Subject {
    /// 代表の道筋 (時刻の表は道筋で持つ)。
    pub(super) const fn path(&self) -> &FoldedPath {
        &self.0
    }
}

/// 組から名前が抜けた後の、中身の鍵。
pub(super) enum Left {
    /// 残りの名前の鍵は変わらない。
    Kept,
    /// 代表が抜けたので、残りの名前の鍵が `from` から `to` に移った。
    Moved {
        /// 前の鍵。
        from: Subject,
        /// 後の鍵。
        to: Subject,
    },
    /// 知っている名前がもう無い中身の鍵。
    Orphaned(Subject),
}

/// 組に入っている名前と、その代表。他の名前がまだ見つかっていないリンクのあるファイルは、一つだけの組にする。
#[derive(Debug, Default, Save)]
pub(super) struct Linked(BTreeMap<FoldedPath, FoldedPath>);

impl Linked {
    /// `name` の中身の鍵。
    pub(super) fn subject(&self, name: &FoldedPath) -> Subject {
        Subject(self.head(name).clone())
    }

    /// `name` の中身の鍵の道筋を借りる。表を引くだけ・比べるだけの所は、写さないこちらを使う (読み書きのたびに通る)。
    pub(super) fn head<'a>(&'a self, name: &'a FoldedPath) -> &'a FoldedPath {
        self.0.get(name).absent(Absent::NotFound, name)
    }

    /// 組が一つも無いか。
    pub(super) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 組の代表の道筋 (重ねず、道筋の順)。
    pub(super) fn heads(&self) -> Vec<FoldedPath> {
        let mut heads = BTreeSet::new();
        for head in self.0.values() {
            heads.insert(head.clone());
        }
        heads.into_iter().collect()
    }

    /// `name` が組に入っているか。
    pub(super) fn contains(&self, name: &FoldedPath) -> bool {
        self.0.contains_key(name)
    }

    /// `existing` の組に `name` を足す。
    pub(super) fn join(&mut self, existing: &FoldedPath, name: FoldedPath) {
        let head = self.subject(existing).0;
        self.0.insert(existing.clone(), head.clone());
        self.0.insert(name, head);
    }

    /// 組の名前 `name` を組から抜く。代表が抜けたら残りの初めの名前を代表にする。組に無い名前は `None`。
    pub(super) fn leave(&mut self, name: &FoldedPath) -> Option<Left> {
        let head = self.0.remove(name)?;
        let mut rest = Vec::new();
        for (member, other) in &self.0 {
            if *other == head {
                rest.push(member.clone());
            }
        }
        let Some(first) = rest.first().cloned() else { return Some(Left::Orphaned(Subject(head))) };
        if head != *name {
            return Some(Left::Kept);
        }
        for member in &rest {
            self.0.insert(member.clone(), first.clone());
        }
        Some(Left::Moved { from: Subject(head), to: Subject(first) })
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
