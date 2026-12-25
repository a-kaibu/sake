//! ディレクトリの変化を見張る通知の表 (kernel32 の FindFirstChangeNotificationA)。
//!
//! 記憶域を変える API は、変えた道筋と変化の種類を [`Watches::note`] へ渡す。どの操作がどの種類の変化を起こすかは
//! Windows 実機 (guest/chgkinds.golden) で測り、起こす側 (kernel32 の notify) が持つ。ここは、どの通知がその変化を
//! 受けるかと、合図された後の変化を溜めるかだけを決める。表は全てのプロセスで一つで、変化はどのプロセスが起こしても
//! 伝わる (guest/chgchild.golden)。

use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{ObjectId, ProcessId};

use crate::host::FoldedPath;

/// 変化の種類の組 (FILE_NOTIFY_CHANGE_* のビット)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent, valid = |kinds: &Kinds| Kinds::of_filter(kinds.0).is_some())]
pub struct Kinds(u32);

impl Kinds {
    /// 変化が無い。
    pub const NONE: Kinds = Kinds(0);
    /// ファイルの名前 (作る・消す・名前を変える)。
    pub const FILE_NAME: Kinds = Kinds(0x1);
    /// ディレクトリの名前。
    pub const DIR_NAME: Kinds = Kinds(0x2);
    /// 属性。
    pub const ATTRIBUTES: Kinds = Kinds(0x4);
    /// 大きさ。
    pub const SIZE: Kinds = Kinds(0x8);
    /// 書いた時刻。
    pub const LAST_WRITE: Kinds = Kinds(0x10);
    /// 全ての種類。
    pub const ALL: Kinds = Kinds(0x1F);

    /// 通知のフィルタのビットの組。
    ///
    /// # 契約
    /// - 拒む: 空か、[`Kinds::ALL`] の他のビットがあれば `None`
    /// - 後: `bits` の種類の組 @kani(watch_kinds)
    ///
    /// 篩型で絞らない: ビットはどの値でも (範囲を確かめるだけ)
    #[must_use]
    pub const fn of_filter(bits: u32) -> Option<Kinds> {
        if bits == 0 || bits & !Kinds::ALL.0 != 0 { None } else { Some(Kinds(bits)) }
    }

    /// 二つの組の和。
    ///
    /// # 契約
    /// - 後: どちらかにある種類の組 @kani(watch_kinds)
    #[must_use]
    pub const fn with(self, other: Kinds) -> Kinds {
        Kinds(self.0 | other.0)
    }

    /// `happened` のときだけの組。
    ///
    /// # 契約
    /// - 後: `happened` ならこの組、他は空 @kani(watch_kinds)
    #[must_use]
    pub const fn when(self, happened: bool) -> Kinds {
        if happened { self } else { Kinds::NONE }
    }

    /// 二つの組に同じ種類があるか。
    ///
    /// # 契約
    /// - 後: 両方にある種類が一つでもあれば真 @kani(watch_kinds)
    #[must_use]
    pub const fn meets(self, other: Kinds) -> bool {
        self.0 & other.0 != 0
    }
}

/// 通知の識別。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct WatchKey(u32);

/// 見張りの、待っている要求と溜まった変化 (guest/chgkinds.golden の again と eager.*)。
///
/// FindFirstChangeNotificationA と FindNextChangeNotification は要求を一つずつ足し、変化は要求を一つ終えて合図する。
/// 要求が無いあいだの変化は一つに溜まり、次の要求をすぐ終える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Requests {
    /// 終わっていない要求の数。
    #[save(1)]
    waiting: u32,
    /// 要求の無いあいだに変化があったか。
    #[save(2)]
    missed: bool,
}

impl Requests {
    /// 作ったばかりの通知 (要求が一つ)。
    pub const FIRST: Requests = Requests { waiting: 1, missed: false };

    /// 変化を一つ受けた後の要求と、通知を合図するか。
    ///
    /// # 契約
    /// - 後: 待っている要求があれば一つ減らして合図する。無ければ変化を溜めて合図しない @kani(watch_requests)
    #[must_use]
    pub const fn hear(self) -> (Requests, bool) {
        match self.waiting.checked_sub(1) {
            Some(waiting) => (Requests { waiting, missed: self.missed }, true),
            None => (Requests { waiting: 0, missed: true }, false),
        }
    }

    /// 要求を一つ足した後の要求と、通知が合図されたままか。
    ///
    /// # 契約
    /// - 後: 溜まった変化があれば、それで要求をすぐ終えて合図のまま。無ければ待っている要求を一つ足し (2^32 で止まる)、合図を消す @kani(watch_requests)
    #[must_use]
    pub const fn ask(self) -> (Requests, bool) {
        if self.missed {
            (Requests { waiting: self.waiting, missed: false }, true)
        } else {
            (Requests { waiting: self.waiting.saturating_add(1), missed: false }, false)
        }
    }
}

/// 立てる合図と、それを保持するプロセス (変化を起こしたプロセスと違ってよい)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Raised {
    /// 通知を作ったプロセス。
    #[save(1)]
    pub owner: ProcessId,
    /// 通知の合図。
    #[save(2)]
    pub signal: ObjectId,
}

/// 一つの通知。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Watch {
    /// 見張るディレクトリ。消えれば `None`。
    #[save(1)]
    dir: Option<FoldedPath>,
    /// 下のディレクトリの中も見張るか。
    #[save(2)]
    subtree: bool,
    /// 見張る変化の種類。
    #[save(3)]
    filter: Kinds,
    #[save(4)]
    requests: Requests,
    /// 待つ合図 (待ちで減らない) と、作ったプロセス。
    #[save(5)]
    raised: Raised,
}

/// FindNextChangeNotification の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// 溜まった変化ですぐ終わった (合図のまま)。
    Ready,
    /// 次の変化を待つ (合図を消す)。
    Waiting,
    /// 見張るディレクトリが消えている (合図を消して失敗する)。
    Gone,
}

/// 通知の表。
#[derive(Debug, Default, Save)]
pub struct Watches {
    #[save(1)]
    list: BTreeMap<WatchKey, Watch>,
    #[save(2)]
    next: u32,
}

impl Watches {
    /// 通知が一つも無いか (無ければ変化を調べなくてよい)。
    ///
    /// # 契約
    /// - 後: 表が空なら真 @test(watches_follow_the_measured_requests)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// ディレクトリ `dir` の通知を足す。
    ///
    /// # 契約
    /// - 後: 要求が一つ待っている新しい通知の識別 @test(watches_follow_the_measured_requests)
    /// - 変える: self.list, self.next
    pub fn insert(&mut self, dir: FoldedPath, subtree: bool, filter: Kinds, raised: Raised) -> WatchKey {
        let key = WatchKey(self.next);
        self.next = self.next.wrapping_add(1);
        self.list.insert(key, Watch { dir: Some(dir), subtree, filter, requests: Requests::FIRST, raised });
        key
    }

    /// 通知を消す。
    ///
    /// # 契約
    /// - 後: `key` の通知は表に無い @test(watches_follow_the_measured_requests)
    /// - 変える: self.list
    pub fn remove(&mut self, key: WatchKey) {
        self.list.remove(&key);
    }

    /// 終わるプロセス `owner` の通知を全て消す。
    ///
    /// # 契約
    /// - 後: `owner` の作った通知は表に無く、他のプロセスの通知は元のまま @test(watches_of_an_ended_process_are_forgotten)
    /// - 変える: self.list
    pub fn forget(&mut self, owner: ProcessId) {
        self.list.retain(|_, watch| watch.raised.owner != owner);
    }

    /// 通知 `key` へ次の要求を出す。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ `None`
    /// - 後: 見張るディレクトリが消えていれば `Gone`、他は [`Requests::ask`] の答え @test(watches_follow_the_measured_requests)
    /// - 変える: self.list
    pub fn ask(&mut self, key: WatchKey) -> Option<Asked> {
        let watch = self.list.get_mut(&key)?;
        if watch.dir.is_none() {
            return Some(Asked::Gone);
        }
        let (requests, ready) = watch.requests.ask();
        watch.requests = requests;
        Some(if ready { Asked::Ready } else { Asked::Waiting })
    }

    /// 道筋 `path` に種類 `kinds` の変化が一つ起きた。合図する通知の合図を返す。
    ///
    /// # 契約
    /// - 後: `path` の直ぐ上のディレクトリか、下も見る通知なら上のどれかのディレクトリを見張り、`kinds` のどれかを待つ通知へ [`Requests::hear`] で伝え、合図するものの合図を返す (見張るディレクトリ自身の変化は伝えない) @test(watches_follow_the_measured_requests)
    /// - 変える: self.list
    #[must_use]
    pub fn note(&mut self, path: &FoldedPath, kinds: Kinds) -> Vec<Raised> {
        let Some((_, parent)) = path.parts().split_last() else { return Vec::new() };
        let mut signals = Vec::new();
        for watch in self.list.values_mut() {
            let Some(dir) = &watch.dir else { continue };
            let inside = if watch.subtree { parent.starts_with(dir.parts()) } else { parent == dir.parts() };
            if inside && watch.filter.meets(kinds) {
                let (requests, signal) = watch.requests.hear();
                watch.requests = requests;
                if signal {
                    signals.push(watch.raised);
                }
            }
        }
        signals
    }

    /// ディレクトリ `dir` が消えた。それを見張る通知の合図を返す。
    ///
    /// # 契約
    /// - 後: `dir` を見張る通知はどの種類でも、見張るディレクトリが消えたものになり、その合図を全て返す (guest/chgkinds.golden の own.signaled) @test(watches_follow_the_measured_requests)
    /// - 変える: self.list
    #[must_use]
    pub fn vanished(&mut self, dir: &FoldedPath) -> Vec<Raised> {
        let mut signals = Vec::new();
        for watch in self.list.values_mut() {
            if watch.dir.as_ref() == Some(dir) {
                watch.dir = None;
                signals.push(watch.raised);
            }
        }
        signals
    }

    /// ディレクトリ `from` の名前が `to` になった。
    ///
    /// # 契約
    /// - 後: `from` かその下を見張る通知は、同じ残りを `to` に付けたディレクトリを見張る (合図しない、guest/chgkinds.golden の own.move) @test(watches_follow_the_measured_requests)
    /// - 変える: self.list
    pub fn renamed(&mut self, from: &FoldedPath, to: &FoldedPath) {
        for watch in self.list.values_mut() {
            if let Some(dir) = watch.dir.as_ref().and_then(|dir| dir.rebased(from, to)) {
                watch.dir = Some(dir);
            }
        }
    }
}

#[cfg(kani)]
mod proofs;
