//! 見張っているファイル: メモリに置いたファイルのように、記述子の外で内容の写しを持つ者のために、見張り終えるまでファイルを保ち、
//! 変わった所を覚える。
//!
//! 写しは頁の単位なので、ファイルの終わりより先にも書ける。そこに書いたもの (尾) はファイルの内容ではないが、macOS では最後の頁に残り、
//! 後の書き込みがファイルを伸ばせば内容になる。長さを変えれば消える。尾は内容と同じだけ生きるので、ここで持つ。
//!
//! 内容を変える道は置き場所の口 ([`Store`]) だけなので、置き場所を [`Kept`] で包み、どの操作の変更も漏らさない。

use crate::at_most;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::ops::Range;

use sake_num::len64;

use crate::contents::FileId;
use crate::open::stored;
use crate::store::{ContentId, Space, Side, Store, StoreError, Origin, Outside, Borrowed};
use crate::tree::NodeId;
use crate::{Answer, Failure, Files};

/// 見張っているファイル。名前も記述子も無くなっても、[`Files::unwatch`] まで内容が残る。
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Watched(NodeId);

impl Watched {
    /// 見張っているファイル。
    ///
    /// # 契約
    /// - 後: [`Files::watch`] に渡したファイル @test(changes_reach_the_watcher)
    #[must_use]
    pub const fn file(&self) -> FileId {
        FileId(self.0)
    }
}

/// 置き場所と、見張っているファイルの変わった所。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kept<S> {
    store: S,
    /// 見張っているファイルと、まだ知らせていない変わった所を全て含む範囲。
    changes: BTreeMap<ContentId, (NodeId, Option<Range<u64>>)>,
    /// 尾のあるファイルの、終わりより先に書いたもの。
    tails: BTreeMap<ContentId, Vec<u8>>,
}

/// 二つの範囲を含む、最も狭い範囲。
///
/// # 契約
/// - 後: 始まりは早い方、終わりは遅い方 @test(changes_reach_the_watcher)
fn around(first: Range<u64>, second: Range<u64>) -> Range<u64> {
    first.start.min(second.start)..first.end.max(second.end)
}

impl<S: Store> Kept<S> {
    /// 何も見張っていない置き場所。
    pub(crate) const fn new(store: S) -> Kept<S> {
        Kept { store, changes: BTreeMap::new(), tails: BTreeMap::new() }
    }

    /// 見張っているファイルの全て。
    pub(crate) fn watched(&self) -> impl Iterator<Item = NodeId> {
        self.changes.values().map(|(id, _)| *id)
    }

    /// `file` の `at` からの、写しに見せるもの: 内容と、その後に続く尾。
    ///
    /// # 契約
    /// - 後: 読んだ長さ。`out` の先頭が内容で、終わりより先は尾 @test(what_is_past_the_end_stays_in_the_page)
    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &mut [u8]) -> Result<usize, StoreError>)]
    pub(crate) fn shown(&mut self, file: ContentId, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        let read = self.store.read(file, at, out)?;
        let Some(tail) = self.tails.get(&file) else { return Ok(read) };
        let past = at.saturating_add(len64(read)).checked_sub(self.store.size(file)?);
        let Some(left) = past.and_then(|past| tail.get(usize::try_from(past).ok()?..)) else { return Ok(read) };
        let room = out.get_mut(read..).absent_default(Absent::PastEnd);
        let count = room.len().min(left.len());
        room.iter_mut().zip(left).for_each(|(to, from)| *to = *from);
        Ok(read.saturating_add(count))
    }

    /// `file` の `fresh` を、変わった所として覚える。
    ///
    /// # 契約
    /// - 後: 見張っていれば、`fresh` が変わった所に入る。空の範囲は何も変えない @test(changes_reach_the_watcher)
    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>))]
    fn note(&mut self, file: ContentId, fresh: Range<u64>) {
        if fresh.is_empty() {
            return;
        }
        if let Some((_, changed)) = self.changes.get_mut(&file) {
            *changed = Some(match changed.take() {
                Some(before) => around(before, fresh),
                None => fresh,
            });
        }
    }
}

impl<O: Origin> Kept<Outside<O>> {
    /// 置き場所の [`Outside::lend`]。
    ///
    /// # 契約
    /// - 拒む: [`Outside::lend`] と同じ
    /// - 後: [`Outside::lend`] と同じ @test(a_lent_file_reads_like_a_put_one)
    pub(crate) fn lend(&mut self, file: ContentId, far: Borrowed) -> Result<(), StoreError> {
        self.store.lend(file, far)
    }
}

impl<S: Store> Store for Kept<S> {
    #[flux_rs::spec(fn(&mut Self, ContentId) -> Result<(), StoreError>)]
    fn create(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.store.create(file)
    }

    fn size(&self, file: ContentId) -> Result<u64, StoreError> {
        self.store.size(file)
    }

    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &mut [u8]) -> Result<usize, StoreError>)]
    fn read(&mut self, file: ContentId, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        self.store.read(file, at, out)
    }

    /// `at` へ書き、変わった所を覚える。
    ///
    /// # 契約
    /// - 後: `at` からの内容が `data`。ファイルが伸びれば、`at` までの尾は内容になり、新しい終わりより先の尾は残る。見張っていれば、伸びた所と書いた所が変わった所に入る @test(what_is_past_the_end_stays_in_the_page) @test(changes_reach_the_watcher)
    #[flux_rs::spec(fn(&mut Self, ContentId, u64, &[u8]) -> Result<(), StoreError>)]
    fn write(&mut self, file: ContentId, at: u64, data: &[u8]) -> Result<(), StoreError> {
        if data.is_empty() {
            return self.store.write(file, at, data);
        }
        let (size, end) = (self.store.size(file)?, at.saturating_add(len64(data.len())));
        self.note(file, at.min(size)..end);
        self.store.write(file, at, data)?;
        let Some(grown) = end.checked_sub(size).filter(|grown| *grown > 0) else { return Ok(()) };
        let Some(mut tail) = self.tails.remove(&file) else { return Ok(()) };
        // (終わりから `at` までの尾は内容になり、`data` の下は消え、新しい終わりより先は残る)
        let left = tail.split_off(at_most(grown, tail.len()));
        if let Ok(gap) = usize::try_from(at.saturating_sub(size)) {
            tail.truncate(gap);
        }
        if !left.is_empty() {
            self.tails.insert(file, left);
        }
        if tail.is_empty() { Ok(()) } else { self.store.write(file, size, &tail) }
    }

    /// 長さを変え、変わった所を覚える。
    ///
    /// # 契約
    /// - 後: 長さは `size` で、変われば尾は消える。見張っていれば、伸びた所か、無くなった所と、消えた尾が変わった所に入る @test(what_is_past_the_end_stays_in_the_page) @test(changes_reach_the_watcher)
    #[flux_rs::spec(fn(&mut Self, ContentId, u64) -> Result<(), StoreError>)]
    fn resize(&mut self, file: ContentId, size: u64) -> Result<(), StoreError> {
        let before = self.store.size(file)?;
        if before != size {
            let tail = self.tails.remove(&file).map(|tail| len64(tail.len())).absent(Absent::NotFound, 0);
            self.note(file, before.min(size)..before.saturating_add(tail).max(size));
        }
        self.store.resize(file, size)
    }

    /// 塊を取っておき、伸びた所を覚える。
    ///
    /// # 契約
    /// - 後: 伸びれば、前の終わりより先の尾は内容になる。見張っていれば、伸びた所が変わった所に入る @test(what_is_past_the_end_stays_in_the_page) @test(changes_reach_the_watcher)
    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>, bool) -> Result<(), StoreError>)]
    fn reserve(&mut self, file: ContentId, span: Range<u64>, grow: bool) -> Result<(), StoreError> {
        let size = self.store.size(file)?;
        self.store.reserve(file, span, grow)?;
        let grown = self.store.size(file)?;
        if grown <= size {
            return Ok(());
        }
        self.note(file, size..grown);
        let Some(mut tail) = self.tails.remove(&file) else { return Ok(()) };
        let left = tail.split_off(at_most(grown.saturating_sub(size), tail.len()));
        if !left.is_empty() {
            self.tails.insert(file, left);
        }
        if tail.is_empty() { Ok(()) } else { self.store.write(file, size, &tail) }
    }

    /// 範囲を 0 にし、変わった所を覚える。
    ///
    /// # 契約
    /// - 後: 終わりより先の尾も、範囲の中は 0。見張っていれば、範囲が変わった所に入る @test(what_is_past_the_end_stays_in_the_page) @test(changes_reach_the_watcher)
    #[flux_rs::spec(fn(&mut Self, ContentId, Range<u64>) -> Result<(), StoreError>)]
    fn punch(&mut self, file: ContentId, span: Range<u64>) -> Result<(), StoreError> {
        let size = self.store.size(file)?;
        let Range { start: at, end } = span;
        if at < end.min(size) {
            self.note(file, at..end.min(size));
        }
        if let Some(tail) = self.tails.get_mut(&file) {
            let within = |position: u64| at_most(position.saturating_sub(size), tail.len());
            let (from, to) = (within(at), within(end));
            tail.get_mut(from..to).absent_default(Absent::PastEnd).fill(0);
        }
        self.store.punch(file, at..end)
    }

    fn held(&self, file: ContentId) -> Result<u64, StoreError> {
        self.store.held(file)
    }

    fn next(&self, file: ContentId, at: u64, side: Side) -> Result<Option<u64>, StoreError> {
        self.store.next(file, at, side)
    }

    fn space(&self) -> Space {
        self.store.space()
    }

    /// 内容を捨てる。
    ///
    /// # 契約
    /// - 後: `file` の内容は無い @test(contents_are_kept_as_written)
    #[flux_rs::spec(fn(&mut Self, ContentId) -> Result<(), StoreError>)]
    fn remove(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.tails.remove(&file);
        self.store.remove(file)
    }
}

impl<S: Store> Files<S> {
    /// `file` を見張り始める。
    ///
    /// # 契約
    /// - 後: 名前と記述子が無くなっても内容は残り、この後に変わった所を [`Files::changes`] が知らせる @test(changes_reach_the_watcher)
    pub fn watch(&mut self, FileId(id): FileId) -> Answer<Watched> {
        if !self.tree.has(id) || self.store.changes.contains_key(&id.content()) {
            return Err(Failure::Broken("見張れないファイル"));
        }
        self.tree.hold(id);
        self.store.changes.insert(id.content(), (id, None));
        Ok(Watched(id))
    }

    /// 前に尋ねてから変わった所の全てを含む範囲。
    ///
    /// # 契約
    /// - 後: 変わった所を全て含む。終わりは、縮む前か変わった後の長さのうち長い方まで @test(changes_reach_the_watcher)
    #[flux_rs::spec(fn(&mut Self, &Watched) -> Option<Range<u64>>)]
    pub fn changes(&mut self, watched: &Watched) -> Option<Range<u64>> {
        let file = watched.0.content();
        let changed = self.store.changes.get(&file)?.1.clone()?;
        self.store.changes.insert(file, (watched.0, None));
        Some(changed)
    }

    /// 見張る者の持つ写しの、`at` からの内容 `data` をファイルへ戻す。
    ///
    /// # 契約
    /// - 後: `at` から、`data` のうちファイルに収まる所までの内容が `data`。長さは変わらず、変わった所にも入らない。終わりより先は、ファイルの尾になる @test(changes_reach_the_watcher) @test(what_is_past_the_end_stays_in_the_page)
    #[flux_rs::spec(fn(&mut Self, &Watched, u64, &[u8]) -> Result<(), Failure>)]
    pub fn put_back(&mut self, watched: &Watched, at: u64, data: &[u8]) -> Answer<()> {
        let file = watched.0.content();
        let left = self.store.size(file).map_err(stored)?.checked_sub(at).ok_or(Failure::Broken("ファイルの終わりより先の頁を戻す"))?;
        let (inside, past) = data.split_at(at_most(left, data.len()));
        if !inside.is_empty() {
            self.store.store.write(file, at, inside).map_err(stored)?;
        }
        if past.iter().any(|byte| *byte != 0) {
            self.store.tails.insert(file, past.to_vec());
        } else if !past.is_empty() {
            self.store.tails.remove(&file);
        }
        Ok(())
    }

    /// 見張り終える。
    ///
    /// # 契約
    /// - 後: 名前も使うものも無ければ、ファイルは消える @test(changes_reach_the_watcher)
    pub fn unwatch(&mut self, Watched(id): Watched) -> Answer<()> {
        self.store.changes.remove(&id.content());
        let freed = self.tree.release(id)?;
        self.discard(freed)
    }
}
