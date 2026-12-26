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
//! - SetFileTime で決めた (か、動かさないと決めた) 書いた時刻と触れた時刻は、そのハンドルで後から書いても動かない。他のハンドルで書けば動く
//!   (guest/timekeep.golden)。
//! - 中の名前を作る・消す・移すと、そのディレクトリの書いた時刻が動く。中のファイルに書いても動かない。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::Instant;

use crate::host::FoldedPath;

/// 一つの名前の時刻 (FILETIME) と番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Stamp {
    /// 作った時刻。
    #[save(1)]
    pub created: u64,
    /// 最後に触れた時刻。
    #[save(2)]
    pub accessed: u64,
    /// 最後に書いた時刻。
    #[save(3)]
    pub written: u64,
    /// 実行の間、名前ごとに違う番号 (移しても変わらない)。
    #[save(4)]
    pub number: u64,
}

/// 開いたファイルが、そのハンドルでの書き込みで動かさない時刻 (SetFileTime で決めたもの)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Pinned {
    /// 触れた時刻。
    #[save(1)]
    pub accessed: bool,
    /// 書いた時刻。
    #[save(2)]
    pub written: bool,
}

/// 一つの時刻への SetFileTime の求め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// 何もしない。
    Leave,
    /// 値は変えず、そのハンドルでの書き込みでも動かさない。
    Pin,
    /// この時刻にし、そのハンドルでの書き込みで動かさない。
    Set(u64),
}

impl Wish {
    /// 時刻 `time` への求めの答え。
    ///
    /// # 契約
    /// - 後: [`Wish::Set`] ならその時刻、他は `time` @kani(stamp_set_times)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (選ぶだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u64) -> u64)]
    const fn over(self, time: u64) -> u64 {
        match self {
            Wish::Leave | Wish::Pin => time,
            Wish::Set(wanted) => wanted,
        }
    }
}

/// 三つの時刻への SetFileTime の求め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wishes {
    /// 作った時刻。
    pub created: Wish,
    /// 触れた時刻。
    pub accessed: Wish,
    /// 書いた時刻。
    pub written: Wish,
}

impl Pinned {
    /// `wishes` の後の、動かさない時刻。
    ///
    /// # 契約
    /// - 後: 求めのある触れた時刻と書いた時刻が加わる (一度加わったものは残る、guest/timekeep.golden の undone) @kani(stamp_set_times) @test(sake::guests timekeep::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 印はどの組でも (足すだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, Wishes) -> Self)]
    pub const fn after(self, wishes: Wishes) -> Pinned {
        Pinned {
            accessed: self.accessed || !matches!(wishes.accessed, Wish::Leave),
            written: self.written || !matches!(wishes.written, Wish::Leave),
        }
    }
}

impl Stamp {
    /// 時刻 `now` に、`pinned` を動かさないハンドルで書いた後の時刻。
    ///
    /// # 契約
    /// - 後: 触れた時刻と書いた時刻のうち、動かさないもの以外が `now` になる (作った時刻と番号はそのまま) @kani(stamp_access_time) @test(sake::guests timekeep::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (選ぶだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u64, Pinned) -> Self)]
    const fn at_write(self, now: u64, pinned: Pinned) -> Stamp {
        Stamp {
            accessed: if pinned.accessed { self.accessed } else { now },
            written: if pinned.written { self.written } else { now },
            ..self
        }
    }

    /// 三つの時刻を `wishes` で決めた後の時刻。
    ///
    /// # 契約
    /// - 後: 求めのある時刻がその値になる (番号はそのまま) @kani(stamp_set_times) @test(sake::guests instcalls::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (選ぶだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, Wishes) -> Self)]
    const fn set(self, wishes: Wishes) -> Stamp {
        Stamp {
            created: wishes.created.over(self.created),
            accessed: wishes.accessed.over(self.accessed),
            written: wishes.written.over(self.written),
            number: self.number,
        }
    }
}

/// 空いた名前の作った時刻を覚えている長さ (15 秒、100 ナノ秒の単位)。
pub const TUNNEL: u64 = 150_000_000;

/// 空いた名前の前のファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Left {
    /// 作った時刻。
    #[save(1)]
    created: u64,
    /// 空いた時刻。
    #[save(2)]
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
#[derive(Debug, Default, Save)]
pub struct Stamps {
    #[save(1)]
    known: BTreeMap<FoldedPath, Stamp>,
    /// 空いた名前の前のファイル ([`TUNNEL`] の間)。
    #[save(2)]
    left: BTreeMap<FoldedPath, Left>,
    /// 最後に渡した番号。
    #[save(3)]
    last: u64,
    /// 実行を始めた時の壁時計 (FILETIME)。初めて時刻が要るときに、壁時計を一度だけ読んで決める。
    #[save(4)]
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
    /// - 後: 覚えている時刻と番号、無ければ新しい番号と、三つの時刻が `now` のもの @test(open_files_follow_the_model)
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

    /// 道筋 `path` の覚えている時刻と番号。
    #[must_use]
    pub fn known(&self, path: &FoldedPath) -> Option<Stamp> {
        self.known.get(path).copied()
    }

    /// `from` の時刻と番号を `to` のものにもする (同じ中身の代表の名前が替わった)。
    pub fn copied(&mut self, from: &FoldedPath, to: &FoldedPath) {
        if let Some(stamp) = self.known(from) {
            self.known.insert(to.clone(), stamp);
        }
    }

    /// 道筋 `path` の名前が時刻 `now` にディレクトリに加わった。
    pub fn entered(&mut self, path: &FoldedPath, now: u64) {
        self.touch_above(path, now);
    }

    /// 道筋 `path` を新しい番号で覚える。
    ///
    /// # 契約
    /// - 後: `path` は新しい番号で、作った時刻が `created`、触れた時刻と書いた時刻が `now` のものになり、それを返す @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, FoldedPath, u64, u64) -> Stamp)]
    fn enroll(&mut self, path: FoldedPath, created: u64, now: u64) -> Stamp {
        self.last = self.last.wrapping_add(1);
        let stamp = Stamp { created, accessed: now, written: now, number: self.last };
        self.known.insert(path, stamp);
        stamp
    }

    /// 道筋 `path` のあるディレクトリの中の名前が時刻 `now` に変わった。
    ///
    /// # 契約
    /// - 後: 根でなければ、`path` のあるディレクトリの触れた時刻と書いた時刻が `now` になる @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, u64))]
    fn touch_above(&mut self, path: &FoldedPath, now: u64) {
        if let Some(above) = path.parent() {
            self.wrote(&above, now, Pinned::default());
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

    /// 名前 `path` の前のファイルの作った時刻を忘れる (次に作るファイルはトンネリングで継がない)。
    pub fn forget_vacated(&mut self, path: &FoldedPath) {
        self.left.remove(path);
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
            Entry::File => self.left.get(&path).and_then(|left| left.heir(now)).absent(Absent::NotFound, now),
            Entry::Directory => now,
        };
        self.enroll(path, created, now)
    }

    /// 道筋 `path` のファイルを時刻 `now` に、`pinned` を動かさないハンドルで書いた。
    ///
    /// # 契約
    /// - 後: [`Stamp::at_write`] の時刻にする (覚えていなければ `now` に作ったもの) @test(open_files_follow_the_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &FoldedPath, Wishes, u64))]
    pub fn set(&mut self, path: &FoldedPath, wishes: Wishes, now: u64) {
        let stamp = self.of(path, now).set(wishes);
        self.known.insert(path.clone(), stamp);
    }

    /// `from` のファイルを時刻 `now` に `to` へ写した (CopyFile)。`over` は `to` が前から在ったか。
    ///
    /// # 契約
    /// - 後: `to` の書いた時刻は `from` の書いた時刻、触れた時刻は `now` になる (作った時刻と番号は、前から在ればそのまま、無ければ [`Stamps::born`] のもの) @test(open_files_follow_the_model) @test(sake::guests filetimes::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (覚えるだけ)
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
        self.known = std::mem::take(&mut self.known).into_iter().map(|(path, stamp)| (path.rebased(from, to).absent(Absent::Declined, path), stamp)).collect();
        if let Some(created) = self.left.get(to).and_then(|left| left.heir(now)) {
            self.known.insert(to.clone(), Stamp { created, ..moved });
        }
        self.touch_above(from, now);
        self.touch_above(to, now);
    }
}

#[cfg(kani)]
mod proofs;
