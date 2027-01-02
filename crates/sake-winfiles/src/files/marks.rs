//! 印と、開くのを妨げるもの、名前の変更と記述子。

use sake_advapi32_core::inherit::{Node, Record};
use sake_host::{FileToken, FoldedPath, HostPath, Namespace};
use sake_num::{Absent, OrAbsent as _};

use crate::attributes::Marks;
use crate::stamps::{Entry, Pinned};

use super::{FileKey, Files, Obstacle, Opening};
use super::linked::Linked;
use super::open_file::{OpenFile, Unsent};

impl Files {
    /// 道筋 `path` の名前の属性を `marks` にする (作ったとき、属性を変えたとき、写した先)。
    ///
    /// # 契約
    /// - 後: `path` の印を `marks` にする。作った直後の印 (覚えていない名前と同じ答え) なら覚えずに忘れる (表を伸ばさない) @test(sake::guests fileattr::the_default_host_matches_windows)
    pub fn mark(&mut self, path: FoldedPath, marks: Marks) {
        let subject = self.linked.subject(&path);
        if marks.is_fresh() {
            self.marks.remove(&subject);
        } else {
            self.marks.insert(subject.clone(), marks);
        }
        self.relisted(&path, &subject);
    }

    /// 道筋 `path` の `entry` を時刻 `now` に消した。属性と時刻と番号を忘れる。
    ///
    /// # 契約
    /// - 後: `path` の印は覚えておらず、時刻と番号は [`Stamps::forget`] の通り @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests filetimes::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, Entry, u64))]
    pub fn removed(&mut self, path: &FoldedPath, entry: Entry, now: u64) {
        if self.linked.contains(path) {
            self.detach(path);
        } else {
            self.marks.remove(self.linked.head(path));
            self.securities.removed(self.linked.head(path));
        }
        self.stamps.forget(path, entry, now);
        self.forget_pins(path);
    }

    /// 道筋 `path` の名前の覚えている属性。
    ///
    /// # 契約
    /// - 拒む: 忘れたか覚えていなければ `None`
    /// - 後: [`Files::mark`] で最後に覚えた印 @test(sake::guests fileattr::the_default_host_matches_windows)
    #[must_use]
    pub fn marks<N: Namespace + ?Sized>(&mut self, path: &FoldedPath, storage: &mut N) -> Option<Marks> {
        self.discover(path, storage);
        self.marks.get(self.linked.head(path)).copied()
    }

    /// `path` を `opening` で開けない訳。
    ///
    /// # 契約
    /// - 拒む: 開けるなら `None`
    /// - 後: 消えるのを待つファイルなら [`Obstacle::Vanishing`]、ゲストが閉じていない同じ道筋のどれかと [`Opening::clashes`] なら [`Obstacle::Sharing`] @test(open_files_follow_the_model) @test(sake::guests closedel::the_default_host_matches_windows)
    #[must_use]
    pub fn obstacle<N: Namespace + ?Sized>(&mut self, path: &FoldedPath, opening: Opening, storage: &mut N) -> Option<Obstacle> {
        self.discover(path, storage);
        let subject = self.linked.head(path);
        self.clashing(path, opening, |file| self.linked.head(&file.path) == subject)
    }

    /// 名前 `path` を `opening` で消すか移せない訳。同じ中身の他の名前を開いていても、名前は消せて移せる
    /// (guest/linkshare.golden の delete・share move other)。
    ///
    /// # 契約
    /// - 拒む: できるなら `None`
    /// - 後: 消えるのを待つ名前なら [`Obstacle::Vanishing`]、ゲストが閉じていない同じ名前のどれかと [`Opening::clashes`] なら [`Obstacle::Sharing`] @test(open_files_follow_the_model) @test(sake::guests linkshare::the_default_host_matches_windows)
    #[must_use]
    pub fn name_obstacle(&self, path: &FoldedPath, opening: Opening) -> Option<Obstacle> {
        self.clashing(path, opening, |file| file.path == *path)
    }

    /// `path` が消えるのを待つか、`same` に当たる開いたファイルが `opening` とぶつかる訳。
    pub(super) fn clashing(&self, path: &FoldedPath, opening: Opening, same: impl Fn(&OpenFile) -> bool) -> Option<Obstacle> {
        if self.vanishing.contains(path) {
            return Some(Obstacle::Vanishing);
        }
        let file = self.open.values().any(|file| file.held() && same(file) && file.opening.clashes(opening));
        let directory = self.directories.values().any(|directory| directory.path == *path && directory.opening().clashes(opening));
        (file || directory || self.pinned(path, opening)).then_some(Obstacle::Sharing)
    }

    /// 道筋 `path` のファイルが、消えると決まって残りのハンドルを待っているか。
    ///
    /// # 契約
    /// - 後: FILE_FLAG_DELETE_ON_CLOSE のハンドルを閉じた後で、他のハンドルが残っていれば真 @test(open_files_follow_the_model)
    #[must_use]
    pub fn vanishing(&self, path: &HostPath) -> bool {
        !self.vanishing.is_empty() && self.vanishing.contains(&path.folded())
    }

    /// ゲストが閉じていない、`path` を開いたものがあるか。
    ///
    /// # 契約
    /// - 後: 道筋が `path` でハンドルの残るものがあれば真 @test(open_files_follow_the_model)
    #[must_use]
    pub fn held_at(&self, path: &FoldedPath) -> bool {
        self.open.values().any(|file| file.held() && file.path == *path)
    }

    /// `path` の下 (`path` 自身を含めない) に、ゲストが閉じていないファイルがあるか。
    ///
    /// # 契約
    /// - 後: ゲストが閉じていないどれかの道筋が `path` より長く `path` で始まるか @test(open_files_follow_the_model)
    #[must_use]
    pub fn held_below(&self, path: &FoldedPath) -> bool {
        let below = |other: &FoldedPath| other.parts().len() > path.parts().len() && other.parts().starts_with(path.parts());
        self.open.values().any(|file| file.held() && below(&file.path)) || self.directories.values().any(|directory| below(&directory.path))
    }

    /// `path` を開いたものが表に残っているか (ゲストが閉じて要求の終端を待つものも含める)。
    ///
    /// # 契約
    /// - 後: 道筋が `path` のものが表にあるか @test(open_files_follow_the_model)
    #[must_use]
    pub fn in_table(&self, path: &FoldedPath) -> bool {
        self.open.values().any(|file| file.path == *path)
    }

    /// 記憶域で `from` を時刻 `now` に `to` へ移した (MoveFileA)。`over` は `to` に置き換えたファイルが在ったか。`from` とその下の開いたファイルの道筋・長さ・属性・時刻と番号を `to` の下へ付け替え、移す前の `to` のものを忘れる。
    ///
    /// # 契約
    /// - 前: `to` を開いたものは表に無い (移す先に置き換えたファイルの識別は残らない) @caller
    /// - 後: `from` で始まる道筋の開いたもの・長さ・属性・時刻と番号は、同じ残りを `to` に付けた道筋のものになる。`to` の前のものは消える @test(open_files_follow_the_model)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, &FoldedPath, bool, u64))]
    pub fn renamed(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        self.detach(to);
        self.securities.renamed(from, to);
        self.stamps.renamed(from, to, over, now);
        for file in self.open.values_mut() {
            if let Some(path) = file.path.rebased(from, to) {
                file.path = path;
            }
        }
        for directory in self.directories.values_mut() {
            if let Some(path) = directory.path.rebased(from, to) {
                directory.path = path;
            }
        }
        self.linked.rebase(from, to);
        self.lengths = std::mem::take(&mut self.lengths).into_iter().map(|(subject, len)| (Linked::rebased(subject, from, to), len)).collect();
        self.vanishing = std::mem::take(&mut self.vanishing).into_iter().map(|path| path.rebased(from, to).absent(Absent::Declined, path)).collect();
        self.marks = std::mem::take(&mut self.marks).into_iter().map(|(subject, marks)| (Linked::rebased(subject, from, to), marks)).collect();
        self.listed = std::mem::take(&mut self.listed).into_iter().map(|(path, listed)| (path.rebased(from, to).absent(Absent::Declined, path), listed)).collect();
    }

    /// 記述子を一つでも持つか。持たなければ、どの道筋も根から受け継いだままである。
    #[must_use]
    pub const fn secured(&self) -> bool {
        !self.securities.is_empty()
    }

    /// `path` か上のどれかに記述子を置いたか。置いていなければ、根から受け継いだままである。
    #[must_use]
    pub fn governed(&self, path: &FoldedPath) -> bool {
        self.securities.governed(self.linked.head(path))
    }

    /// `path` (種類は `node`) の記述子。
    ///
    /// # 契約
    /// - 拒む: 受け継ぐ中身を測っていなければ `None`
    #[must_use]
    pub fn security(&self, path: &FoldedPath, node: Node) -> Option<Record> {
        self.securities.of(self.linked.head(path), node)
    }

    /// `path` に記述子 `record` を置く。
    ///
    /// # 契約
    /// - 拒む: 下の記述子の中身を測っていなければ偽
    #[must_use]
    pub fn set_security(&mut self, path: &FoldedPath, record: Record) -> bool {
        self.securities.set(self.linked.head(path), record)
    }

    /// `path` に記述子 `record` を置き、下の在るもの `existing` の記述子は変えない。
    ///
    /// # 契約
    /// - 拒む: 下の記述子の中身を測っていなければ偽
    #[must_use]
    pub fn place_security(&mut self, path: &FoldedPath, record: Record, existing: &[(FoldedPath, Node)]) -> bool {
        let existing: Vec<_> = existing.iter().map(|(child, node)| (self.linked.head(child).clone(), *node)).collect();
        self.securities.place(self.linked.head(path), record, &existing)
    }

    /// `path` を移す前に、今の記述子を持つ。
    pub fn pin_security(&mut self, path: &FoldedPath, node: Node) {
        self.securities.pin(self.linked.head(path), node);
    }

    /// 記憶域で `path` のファイルの中身を長さ `len` のものに置き換えた (CopyFileA の写す先)。
    ///
    /// # 契約
    /// - 後: `path` を開いたものがあれば、その長さを `len` にする @test(open_files_follow_the_model)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, u64))]
    pub fn replaced(&mut self, path: &FoldedPath, len: u64) {
        if let Some(known) = self.lengths.get_mut(self.linked.head(path)) {
            *known = len;
        }
    }

    /// 開いたファイルを登録する。`len` は開いた後のホストでの長さ。
    ///
    /// # 契約
    /// - 後: 新しい鍵で、位置 0、未完了の要求 0 の開いたファイルを登録し、その道筋の長さを `len` にして鍵を返す @test(open_files_follow_the_model)
    #[flux_rs::spec(fn(&mut Self, FileToken, FoldedPath, Opening, u64) -> FileKey)]
    pub fn insert(&mut self, token: FileToken, path: FoldedPath, opening: Opening, len: u64) -> FileKey {
        let key = FileKey::new(self.next);
        self.next = self.next.wrapping_add(1);
        self.lengths.insert(self.linked.subject(&path), len);
        self.refresh(&path, len);
        self.open.insert(key, OpenFile { token, path, opening, position: 0, handles: 1, in_flight: 0, unsent: Unsent::Nothing, pinned: Pinned::default() });
        key
    }
}
