//! 名前と時刻と長さを追う。

use sake_host::{FoldedPath, Namespace};

use crate::stamps::{Entry, Pinned, Stamp};

use super::{Files, Length, Listed, shared_node};
use super::linked::{Left, Subject};

impl Files {
    /// 実行の時刻 `now` のファイルの時刻 ([`Stamps::clock`])。
    pub fn clock<F: FnOnce() -> u64>(&mut self, now: kome::Instant, wall: F) -> u64 {
        self.stamps.clock(now, wall)
    }

    /// 名前 `path` の中身の時刻と番号 ([`Stamps::of`])。
    ///
    /// # 契約
    /// - 後: 同じ中身を指すどの名前でも同じ時刻と番号 @test(sake::guests linkshare::the_default_host_matches_windows)
    pub fn stamp(&mut self, path: &FoldedPath, now: u64) -> Stamp {
        self.stamps.of(self.linked.subject(path).path(), now)
    }

    /// 名前 `path` の前のファイルの作った時刻を忘れる ([`Stamps::forget_vacated`])。
    pub fn forget_vacated(&mut self, path: &FoldedPath) {
        self.stamps.forget_vacated(path);
    }

    /// 名前 `path` に `entry` を時刻 `now` に作った ([`Stamps::born`])。
    ///
    /// # 契約
    /// - 前: `path` はどの組にも入っていない @caller
    /// - 後: [`Stamps::born`] の通り @test(sake::guests filetimes::the_default_host_matches_windows)
    pub fn born(&mut self, path: FoldedPath, entry: Entry, now: u64) -> Stamp {
        self.stamps.born(path, entry, now)
    }

    /// 名前 `path` の中身を時刻 `now` に書いた ([`Stamps::wrote`])。
    ///
    /// # 契約
    /// - 後: 同じ中身を指すどの名前の時刻も動く @test(sake::guests linkshare::the_default_host_matches_windows)
    pub fn wrote(&mut self, path: &FoldedPath, now: u64, pinned: Pinned) {
        self.stamps.wrote(self.linked.subject(path).path(), now, pinned);
    }

    /// `from` の中身を時刻 `now` に `to` へ写した ([`Stamps::wrote_copy`])。
    ///
    /// # 契約
    /// - 後: [`Stamps::wrote_copy`] を中身の鍵で行う @test(sake::guests filetimes::the_default_host_matches_windows)
    pub fn wrote_copy(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        let (from, to) = (self.linked.subject(from), self.linked.subject(to));
        self.stamps.wrote_copy(from.path(), to.path(), over, now);
    }

    /// 名前 `existing` の中身を指す名前 `name` を足した (CreateHardLinkA)。`len` は中身の長さ。
    ///
    /// # 契約
    /// - 後: 二つの名前は属性・時刻・長さ・共有・錠を共にし、一覧の情報はどちらも今のものになる。`name` のあるディレクトリの書いた時刻が `now` になる @test(sake::guests linkshare::the_default_host_matches_windows) @test(sake::guests hardlink::the_default_host_matches_windows)
    pub fn link(&mut self, existing: &FoldedPath, name: FoldedPath, Length { len, now }: Length) {
        self.stamp(existing, now);
        self.stamps.entered(&name, now);
        self.linked.join(existing, name.clone());
        self.refresh(existing, len);
        self.refresh(&name, len);
    }

    /// 名前 `path` がリンクのあるファイルの知らない名前なら、同じ中身の組に入れる (前の実行で作られたリンク)。組が一つも
    /// 無ければ記憶域に尋ねない。
    ///
    /// # 契約
    /// - 後: `path` の中身が組のもののどれかと同じなら、その組に入る。他は変えない @test(a_link_made_before_the_run_is_found)
    pub(super) fn discover<N: Namespace + ?Sized>(&mut self, path: &FoldedPath, storage: &mut N) {
        if self.linked.is_empty() || self.linked.contains(path) {
            return;
        }
        let Some(wanted) = shared_node(path, storage) else { return };
        for head in self.linked.heads() {
            if shared_node(&head, storage) == Some(wanted) {
                self.linked.join(&head, path.clone());
                return;
            }
        }
    }

    /// 名前 `path` のファイルに他の名前もある。まだどの組にも無ければ組に入れる (知っている組に同じ中身が無ければ一つだけの組)。
    ///
    /// # 契約
    /// - 後: `path` は組に入り、一覧の情報は今のものになる。後で他の名前が開くか聞かれれば同じ組になる @test(a_link_made_before_the_run_is_found)
    pub fn linked_file<N: Namespace + ?Sized>(&mut self, path: &FoldedPath, len: u64, storage: &mut N) {
        self.discover(path, storage);
        if !self.linked.contains(path) {
            self.linked.join(path, path.clone());
        }
        self.refresh(path, len);
    }

    /// 組の名前 `path` の、ディレクトリの一覧に出る情報。開いているか組に無い名前は `None` (今の情報を出す)。
    ///
    /// # 契約
    /// - 後: 組の名前で、ゲストが開いていなければ、最後にその名前で触れたときの情報 @test(sake::guests linkshare::the_default_host_matches_windows)
    #[must_use]
    pub fn listed(&self, path: &FoldedPath) -> Option<Listed> {
        if self.held_at(path) {
            return None;
        }
        self.listed.get(path).copied()
    }

    /// 組の名前 `path` の一覧の情報を今のものにする。
    pub(super) fn refresh(&mut self, path: &FoldedPath, len: u64) {
        if !self.linked.contains(path) {
            return;
        }
        let subject = self.linked.subject(path);
        let listed = Listed { marks: self.marks.get(&subject).copied(), len, stamp: self.stamps.known(subject.path()) };
        self.listed.insert(path.clone(), listed);
    }

    /// 属性を変えた組の名前 `path` の一覧の情報を今のものにする (長さは開いていなければ一覧のもの)。
    pub(super) fn relisted(&mut self, path: &FoldedPath, subject: &Subject) {
        let Some(listed) = self.listed.get(path) else { return };
        let mut len = listed.len;
        if let Some(open) = self.lengths.get(subject) {
            len = *open;
        }
        self.refresh(path, len);
    }

    /// 名前 `path` が無くなった。他の名前の残る中身の状態は、代表が替われば新しい鍵へ移して残し、残らなければ忘れる。
    pub(super) fn detach(&mut self, path: &FoldedPath) {
        self.listed.remove(path);
        let own = self.linked.subject(path);
        match self.linked.leave(path) {
            Some(Left::Kept) => {}
            Some(Left::Moved { from, to }) => {
                if let Some(marks) = self.marks.remove(&from) {
                    self.marks.insert(to.clone(), marks);
                }
                if let Some(len) = self.lengths.remove(&from) {
                    self.lengths.insert(to.clone(), len);
                }
                self.stamps.copied(from.path(), to.path());
                self.securities.renamed(from.path(), to.path());
            }
            Some(Left::Orphaned(gone)) => {
                self.marks.remove(&gone);
                self.lengths.remove(&gone);
                self.securities.removed(gone.path());
            }
            None => {
                self.marks.remove(&own);
                self.lengths.remove(&own);
            }
        }
    }
}
