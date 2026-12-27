//! 作成・書き込み・削除・改名の時刻。

use sake_host::FoldedPath;
use sake_num::{Absent, OrAbsent as _};

use super::{Entry, Pinned, Stamp, Stamps, Wishes};

impl Stamps {
    /// 名前 `path` の前のファイルの作った時刻を忘れる (次に作るファイルはトンネリングで継がない)。
    pub fn forget_vacated(&mut self, path: &FoldedPath) {
        self.left.remove(path);
    }

    /// 道筋 `path` に `entry` を時刻 `now` に作った。
    ///
    /// # 契約
    /// - 後: `path` は新しい番号で、書いた時刻が `now`、作った時刻が `now` (ファイルで、同じ名前のファイルが空いてから [`TUNNEL`] の間なら前のファイルのもの) のものになり、それを返す。あるディレクトリの書いた時刻も `now` になる @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, FoldedPath, Entry, u64) -> Stamp)]
    pub fn born(&mut self, path: FoldedPath, entry: Entry, now: u64) -> Stamp {
        self.touch_above(&path, now);
        let created = match entry {
            Entry::File => self.left.get(&path).and_then(|left| left.heir(now)).absent(Absent::NotFound, now),
            Entry::Directory => now,
        };
        self.enroll(path, created, now)
    }

    /// 道筋 `path` のファイルを時刻 `now` に、`pinned` を動かさないハンドルで書いた。
    ///
    /// # 契約
    /// - 後: [`Stamp::at_write`] の時刻にする (覚えていなければ `now` に作ったもの) @test(open_files_follow_the_model)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, u64, Pinned))]
    pub fn wrote(&mut self, path: &FoldedPath, now: u64, pinned: Pinned) {
        match self.known.get_mut(path) {
            Some(stamp) => *stamp = stamp.at_write(now, pinned),
            None => {
                self.enroll(path.clone(), now, now);
            }
        }
    }

    /// 道筋 `path` の三つの時刻を、時刻 `now` に `wishes` で決めた。
    ///
    /// # 契約
    /// - 後: [`Stamp::set`] の時刻にする (覚えていなければ `now` に作ったものから) @test(open_files_follow_the_model)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, Wishes, u64))]
    pub fn set(&mut self, path: &FoldedPath, wishes: Wishes, now: u64) {
        let stamp = self.of(path, now).set(wishes);
        self.known.insert(path.clone(), stamp);
    }

    /// `from` のファイルを時刻 `now` に `to` へ写した (CopyFile)。`over` は `to` が前から在ったか。
    ///
    /// # 契約
    /// - 後: `to` の書いた時刻は `from` の書いた時刻、触れた時刻は `now` になる (作った時刻と番号は、前から在ればそのまま、無ければ [`Stamps::born`] のもの) @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, &FoldedPath, bool, u64))]
    pub fn wrote_copy(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        let written = self.of(from, now).written;
        let stamp = if over { self.of(to, now) } else { self.born(to.clone(), Entry::File, now) };
        self.known.insert(to.clone(), Stamp { accessed: now, written, ..stamp });
    }

    /// 道筋 `path` の `entry` を時刻 `now` に消した。
    ///
    /// # 契約
    /// - 後: `path` を覚えておらず、ファイルなら空いた名前の作った時刻を覚え、あるディレクトリの書いた時刻が `now` になる @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, Entry, u64))]
    pub fn forget(&mut self, path: &FoldedPath, entry: Entry, now: u64) {
        let gone = self.of(path, now);
        self.known.remove(path);
        match entry {
            Entry::File => self.vacate(path.clone(), gone.created, now),
            Entry::Directory => {}
        }
        self.touch_above(path, now);
    }

    /// `from` を時刻 `now` に `to` へ移した。`over` は `to` に置き換えたファイルが在ったか。
    ///
    /// # 契約
    /// - 前: `from` と `to` は違う道筋 @caller
    /// - 後: `over` なら `to` の前のファイルを消したことにする。`from` とその下のものは同じ残りを `to` に付けた道筋のものになり、`to` は空いた名前の作った時刻を (在れば) 継ぐ。`from` は空いた名前になり、二つのディレクトリの書いた時刻が `now` になる @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, &FoldedPath, bool, u64))]
    pub fn renamed(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        let moved = self.of(from, now);
        if over {
            self.forget(to, Entry::File, now);
        }
        self.known.remove(to);
        self.vacate(from.clone(), moved.created, now);
        self.known = std::mem::take(&mut self.known).into_iter().map(|(path, stamp)| (path.rebased(from, to).absent(Absent::Declined, path), stamp)).collect();
        if let Some(created) = self.left.get(to).and_then(|left| left.heir(now)) {
            self.known.insert(to.clone(), Stamp { created, ..moved });
        }
        self.touch_above(from, now);
        self.touch_above(to, now);
    }
}
