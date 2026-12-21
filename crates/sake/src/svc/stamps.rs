//! 名前 (ファイルとディレクトリ) の時刻と番号。
//!
//! sake の記憶域は時刻も番号も持たないので、実行の間だけ道筋ごとに覚える。作ったことも書いたことも無い名前は、初めて尋ねた
//! 時刻に作ったものとする (実機の時刻は実行のたびに違うので、比べられるのは前後と同じかどうかだけ、guest/filetimes.golden)。

use std::collections::BTreeMap;

use crate::host::HostPath;
use crate::svc::files::rebased;

/// 一つの名前の時刻 (FILETIME) と番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// 作った時刻。
    pub created: u64,
    /// 最後に書いた時刻。
    pub written: u64,
    /// 実行の間、名前ごとに違う番号 (移しても変わらない)。
    pub number: u64,
}

impl Stamp {
    /// 最後に触れた時刻: 作った時刻と書いた時刻の遅い方。
    ///
    /// # 契約
    /// - 後: `created` と `written` の大きい方 @kani(stamp_access_time)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64)]
    pub const fn accessed(self) -> u64 {
        if self.created > self.written { self.created } else { self.written }
    }
}

/// 時刻と番号の表。道筋は大文字と小文字の違いを除いた形。
#[derive(Debug, Default)]
pub struct Stamps {
    known: BTreeMap<HostPath, Stamp>,
    /// 最後に渡した番号。
    last: u64,
}

impl Stamps {
    /// 道筋 `path` の時刻と番号。覚えていなければ `now` に作ったものとして覚える。
    ///
    /// # 契約
    /// - 後: 覚えている時刻と番号、無ければ新しい番号と、作った時刻も書いた時刻も `now` のもの @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, u64) -> Stamp)]
    pub fn of(&mut self, path: &HostPath, now: u64) -> Stamp {
        match self.known.get(path) {
            Some(stamp) => *stamp,
            None => self.born(path.clone(), now),
        }
    }

    /// 道筋 `path` を時刻 `now` に作った。
    ///
    /// # 契約
    /// - 後: `path` は新しい番号で、作った時刻も書いた時刻も `now` のものになり、それを返す @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, HostPath, u64) -> Stamp)]
    pub fn born(&mut self, path: HostPath, now: u64) -> Stamp {
        self.last = self.last.wrapping_add(1);
        let stamp = Stamp { created: now, written: now, number: self.last };
        self.known.insert(path, stamp);
        stamp
    }

    /// 道筋 `path` のファイルを時刻 `now` に書いた。
    ///
    /// # 契約
    /// - 後: 書いた時刻を `now` にする (作った時刻と番号はそのまま、覚えていなければ `now` に作ったもの) @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, u64))]
    pub fn wrote(&mut self, path: &HostPath, now: u64) {
        let stamp = self.of(path, now);
        self.known.insert(path.clone(), Stamp { written: now, ..stamp });
    }

    /// `from` のファイルを時刻 `now` に `to` へ写した (CopyFile)。
    ///
    /// # 契約
    /// - 後: `to` の書いた時刻は `from` の書いた時刻になる (作った時刻と番号は、前から在ればそのまま、無ければ `now` に作ったもの) @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &HostPath, &HostPath, u64))]
    pub fn copied(&mut self, from: &HostPath, to: &HostPath, now: u64) {
        let written = self.of(from, now).written;
        let stamp = self.of(to, now);
        self.known.insert(to.clone(), Stamp { written, ..stamp });
    }

    /// 道筋 `path` の名前を消した。
    ///
    /// # 契約
    /// - 後: `path` を覚えていない @test(open_files_follow_the_model)
    /// - 変える: self
    pub fn forget(&mut self, path: &HostPath) {
        self.known.remove(path);
    }

    /// `from` を `to` へ移した。
    ///
    /// # 契約
    /// - 後: `to` の前のものを忘れ、`from` とその下のものは同じ残りを `to` に付けた道筋のものになる @test(open_files_follow_the_model)
    /// - 変える: self
    pub fn renamed(&mut self, from: &HostPath, to: &HostPath) {
        self.known.remove(to);
        self.known = std::mem::take(&mut self.known).into_iter().map(|(path, stamp)| (rebased(&path, from, to).unwrap_or(path), stamp)).collect();
    }
}

#[cfg(kani)]
mod proofs;
