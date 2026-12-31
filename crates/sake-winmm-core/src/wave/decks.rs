//! 開いた WAVE の装置の表。読み込みの要求 (`R`) は、答え方を知る層が持つ。

use kome::{IoId, ThreadId};
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::clip::Clip;
use super::deck::Deck;
use crate::unit::Unit;

/// 再生の終わりを待つスレッドの、待った後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Waited {
    /// 成功を答える。
    Answer,
    /// 鳴らすために開いた装置を閉じて成功を答える (最後のエラーは変えない)。
    Close(u32),
}

/// 読んでいるファイルと、読んだ中身。
#[derive(Debug, Save)]
pub struct Load<R> {
    /// 読み終えた後に続ける要求。
    pub request: R,
    /// 読んだ中身。
    pub clip: Option<Clip>,
}

/// WAVE の装置の全て。
#[derive(Debug, Save)]
pub struct WaveDecks<R> {
    /// 装置の番号から装置へ。
    decks: BTreeMap<u32, Deck>,
    /// 読んでいるファイル (要求の番号ごと)。
    loads: BTreeMap<IoId, Load<R>>,
    /// 再生の終わりを待つスレッド。
    waits: BTreeMap<ThreadId, Waited>,
}

impl<R> Default for WaveDecks<R> {
    fn default() -> Self {
        WaveDecks { decks: BTreeMap::new(), loads: BTreeMap::new(), waits: BTreeMap::new() }
    }
}

impl<R> WaveDecks<R> {
    /// 番号 `id` の装置を開いているか。
    #[must_use]
    pub fn open(&self, id: u32) -> bool {
        self.decks.contains_key(&id)
    }

    /// 開いている装置の番号 (小さい順)。
    #[must_use]
    pub fn ids(&self) -> Vec<u32> {
        self.decks.keys().copied().collect()
    }

    /// 名前 `name` の装置の番号と、開いたスレッド。
    ///
    /// # 契約
    /// - 後: 大文字と小文字を区別せずに名前の合う装置。無ければ `None` @test(the_table_finds_what_it_keeps)
    #[must_use]
    pub fn named(&self, name: &str) -> Option<(u32, ThreadId)> {
        self.decks.iter().find(|(_, deck)| deck.name.eq_ignore_ascii_case(name)).map(|(id, deck)| (*id, deck.owner))
    }

    /// 番号 `id` の装置を開いたスレッド。
    #[must_use]
    pub fn owner(&self, id: u32) -> Option<ThreadId> {
        self.decks.get(&id).map(|deck| deck.owner)
    }

    /// 番号 `id` の装置の、開いたファイルの完全な名前。
    ///
    /// # 契約
    /// - 後: 開いていないか、ファイルの無い装置なら `None` @test(the_table_finds_what_it_keeps)
    #[must_use]
    pub fn file(&self, id: u32) -> Option<String> {
        self.decks.get(&id)?.media.as_ref().map(|media| media.full.clone())
    }

    /// 番号 `id` の装置の時の単位。
    #[must_use]
    pub fn unit(&self, id: u32) -> Option<Unit> {
        self.decks.get(&id).map(|deck| deck.unit)
    }

    /// 番号 `id` の装置は、ファイルの名前への play が開いたもの (終わるか止めれば閉じる) か。
    #[must_use]
    pub fn auto_opened(&self, id: u32) -> bool {
        self.decks.get(&id).is_some_and(|deck| deck.once)
    }

    /// 番号 `id` の装置。
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&Deck> {
        self.decks.get(&id)
    }

    /// 番号 `id` の装置を書き換えられる形で。
    #[must_use]
    pub fn get_mut(&mut self, id: u32) -> Option<&mut Deck> {
        self.decks.get_mut(&id)
    }

    /// 番号 `id` の装置を加える。
    pub fn insert(&mut self, id: u32, deck: Deck) {
        self.decks.insert(id, deck);
    }

    /// 番号 `id` の装置を外す。
    #[must_use]
    pub fn remove(&mut self, id: u32) -> Option<Deck> {
        self.decks.remove(&id)
    }

    /// 装置を番号と書き換えられる形で順に。
    pub fn decks_mut(&mut self) -> impl Iterator<Item = (u32, &mut Deck)> {
        self.decks.iter_mut().map(|(id, deck)| (*id, deck))
    }

    /// 要求 `io` で WAVE のファイルを読んでいるか。
    #[must_use]
    pub fn loading(&self, io: IoId) -> bool {
        self.loads.contains_key(&io)
    }

    /// 要求 `io` で読み始める。
    pub fn load(&mut self, io: IoId, request: R) {
        self.loads.insert(io, Load { request, clip: None });
    }

    /// 要求 `io` の読み込み。
    #[must_use]
    pub fn load_mut(&mut self, io: IoId) -> Option<&mut Load<R>> {
        self.loads.get_mut(&io)
    }

    /// 要求 `io` の読み込みを取り出す。待っていたスレッドが終わった読み込みは、これで忘れる。
    pub fn take_load(&mut self, io: IoId) -> Option<Load<R>> {
        self.loads.remove(&io)
    }

    /// スレッド `thread` の待った後にすることを覚える。
    pub fn wait(&mut self, thread: ThreadId, then: Waited) {
        self.waits.insert(thread, then);
    }

    /// スレッド `thread` の待った後にすることを取り出す。
    pub fn take_wait(&mut self, thread: ThreadId) -> Option<Waited> {
        self.waits.remove(&thread)
    }

    /// 読み込みと待ちの覚えを捨てる (プロセスの終わり)。
    pub fn forget_all(&mut self) {
        self.loads.clear();
        self.waits.clear();
    }
}

#[cfg(test)]
mod tests;
