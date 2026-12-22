//! 名前 (ファイルとディレクトリ) の時刻と番号。
//!
//! sake の記憶域は時刻も番号も持たないので、実行の間だけ道筋ごとに覚える。作ったことも書いたことも無い名前は、初めて尋ねた
//! 時刻に作ったものとする (実機の時刻は実行のたびに違うので、比べられるのは前後と同じかどうかだけ)。
//!
//! 時刻の動き方は Windows 実機 (808、guest/filetimes.golden) で測った:
//!
//! - 書く・置き換える・上に写す、は作った時刻と番号を残す。写したファイルの書いた時刻は元のもの。移したものは時刻も番号もそのまま。
//! - 消すか移して空いた名前に、[`TUNNEL`] の間に作るか移したファイルは、前のファイルの作った時刻を継ぐ (NTFS のトンネリング)。番号は
//!   継がない。消したディレクトリの時刻は継がない。
//! - 中の名前を作る・消す・移すと、そのディレクトリの書いた時刻が動く。中のファイルに書いても動かない。

use std::collections::BTreeMap;

use kome::Instant;

use crate::host::FoldedPath;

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

/// 空いた名前の作った時刻を覚えている長さ (15 秒、100 ナノ秒の単位)。
pub const TUNNEL: u64 = 150_000_000;

/// 空いた名前の前のファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Left {
    /// 作った時刻。
    created: u64,
    /// 空いた時刻。
    at: u64,
}

impl Left {
    /// 時刻 `now` にその名前に作ったファイルが継ぐ作った時刻。
    ///
    /// # 契約
    /// - 拒む: 空いてから [`TUNNEL`] を過ぎていれば `None`
    /// - 後: 前のファイルの作った時刻 (時計が戻っていれば、まだ過ぎていない) @kani(stamp_tunnel) @test(sake::guests filetimes::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, u64) -> Option<u64>)]
    const fn heir(self, now: u64) -> Option<u64> {
        if now.saturating_sub(self.at) > TUNNEL { None } else { Some(self.created) }
    }
}

/// 名前の付いたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// ファイル。
    File,
    /// ディレクトリ。
    Directory,
}

/// 時刻と番号の表。道筋は大文字と小文字の違いを除いた形。
#[derive(Debug, Default)]
pub struct Stamps {
    known: BTreeMap<FoldedPath, Stamp>,
    /// 空いた名前の前のファイル ([`TUNNEL`] の間)。
    left: BTreeMap<FoldedPath, Left>,
    /// 最後に渡した番号。
    last: u64,
    /// 実行を始めた時の壁時計 (FILETIME)。初めて時刻が要るときに、壁時計を一度だけ読んで決める。
    epoch: Option<u64>,
}

/// FILETIME の単位 (100 ナノ秒) のナノ秒。
const UNIT_NANOS: u64 = 100;

impl Stamps {
    /// 実行の時刻 `now` のファイルの時刻 (FILETIME)。
    ///
    /// 書くたびにホストの壁時計を読むと、読み書きの多いゲームでホストとの行き来が増える。壁時計は初めの一度だけ読み、その後は実行の
    /// 時刻の進みを足す。壁時計の読みの揺れで、同じ時刻のものが違う時刻に見えることも無い。
    ///
    /// # 契約
    /// - 後: 初めてなら `wall` を一度だけ呼び、始めた時の壁時計を覚える。答えは、それに `now` の 100 ナノ秒の数を足したもの @test(the_file_clock_reads_the_wall_once)
    /// - 変える: self.epoch
    ///
    /// 篩型で絞らない: 時刻はどの値でも (足すだけ)
    #[flux_rs::spec(fn<F>(&mut Self, Instant, F) -> u64)]
    pub fn clock<F: FnOnce() -> u64>(&mut self, now: Instant, wall: F) -> u64 {
        let elapsed = now.nanos() / UNIT_NANOS;
        self.epoch.get_or_insert_with(|| wall().wrapping_sub(elapsed)).wrapping_add(elapsed)
    }

    /// 道筋 `path` の時刻と番号。覚えていなければ `now` に作ったものとして覚える。
    ///
    /// # 契約
    /// - 後: 覚えている時刻と番号、無ければ新しい番号と、作った時刻も書いた時刻も `now` のもの @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, u64) -> Stamp)]
    pub fn of(&mut self, path: &FoldedPath, now: u64) -> Stamp {
        match self.known.get(path) {
            Some(stamp) => *stamp,
            None => self.enroll(path.clone(), now, now),
        }
    }

    /// 道筋 `path` を新しい番号で覚える。
    ///
    /// # 契約
    /// - 後: `path` は新しい番号で、作った時刻が `created`、書いた時刻が `now` のものになり、それを返す @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, FoldedPath, u64, u64) -> Stamp)]
    fn enroll(&mut self, path: FoldedPath, created: u64, now: u64) -> Stamp {
        self.last = self.last.wrapping_add(1);
        let stamp = Stamp { created, written: now, number: self.last };
        self.known.insert(path, stamp);
        stamp
    }

    /// 道筋 `path` のあるディレクトリの中の名前が時刻 `now` に変わった。
    ///
    /// # 契約
    /// - 後: 根でなければ、`path` のあるディレクトリの書いた時刻が `now` になる @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, u64))]
    fn touch_above(&mut self, path: &FoldedPath, now: u64) {
        if let Some(above) = path.parent() {
            self.wrote(&above, now);
        }
    }

    /// 名前 `path` が時刻 `now` に空き、前のファイルの作った時刻は `created` だった。期限を過ぎたものは忘れる。
    ///
    /// # 契約
    /// - 後: `path` の前のファイルを覚え、[`TUNNEL`] を過ぎたものを忘れる @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, FoldedPath, u64, u64))]
    fn vacate(&mut self, path: FoldedPath, created: u64, now: u64) {
        self.left.retain(|_, left| left.heir(now).is_some());
        self.left.insert(path, Left { created, at: now });
    }

    /// 道筋 `path` に `entry` を時刻 `now` に作った。
    ///
    /// # 契約
    /// - 後: `path` は新しい番号で、書いた時刻が `now`、作った時刻が `now` (ファイルで、同じ名前のファイルが空いてから [`TUNNEL`] の間なら前のファイルのもの) のものになり、それを返す。あるディレクトリの書いた時刻も `now` になる @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, FoldedPath, Entry, u64) -> Stamp)]
    pub fn born(&mut self, path: FoldedPath, entry: Entry, now: u64) -> Stamp {
        self.touch_above(&path, now);
        let created = match entry {
            Entry::File => self.left.get(&path).and_then(|left| left.heir(now)).unwrap_or(now),
            Entry::Directory => now,
        };
        self.enroll(path, created, now)
    }

    /// 道筋 `path` のファイルを時刻 `now` に書いた。
    ///
    /// # 契約
    /// - 後: 書いた時刻を `now` にする (作った時刻と番号はそのまま、覚えていなければ `now` に作ったもの) @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, u64))]
    pub fn wrote(&mut self, path: &FoldedPath, now: u64) {
        match self.known.get_mut(path) {
            Some(stamp) => stamp.written = now,
            None => {
                self.enroll(path.clone(), now, now);
            }
        }
    }

    /// `from` のファイルを時刻 `now` に `to` へ写した (CopyFile)。`over` は `to` が前から在ったか。
    ///
    /// # 契約
    /// - 後: `to` の書いた時刻は `from` の書いた時刻になる (作った時刻と番号は、前から在ればそのまま、無ければ [`Stamps::born`] のもの) @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, &FoldedPath, bool, u64))]
    pub fn wrote_copy(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        let written = self.of(from, now).written;
        let stamp = if over { self.of(to, now) } else { self.born(to.clone(), Entry::File, now) };
        self.known.insert(to.clone(), Stamp { written, ..stamp });
    }

    /// 道筋 `path` の `entry` を時刻 `now` に消した。
    ///
    /// # 契約
    /// - 後: `path` を覚えておらず、ファイルなら空いた名前の作った時刻を覚え、あるディレクトリの書いた時刻が `now` になる @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, &FoldedPath, bool, u64))]
    pub fn renamed(&mut self, from: &FoldedPath, to: &FoldedPath, over: bool, now: u64) {
        let moved = self.of(from, now);
        if over {
            self.forget(to, Entry::File, now);
        }
        self.known.remove(to);
        self.vacate(from.clone(), moved.created, now);
        self.known = std::mem::take(&mut self.known).into_iter().map(|(path, stamp)| (path.rebased(from, to).unwrap_or(path), stamp)).collect();
        if let Some(created) = self.left.get(to).and_then(|left| left.heir(now)) {
            self.known.insert(to.clone(), Stamp { created, ..moved });
        }
        self.touch_above(from, now);
        self.touch_above(to, now);
    }
}

#[cfg(kani)]
mod proofs;
