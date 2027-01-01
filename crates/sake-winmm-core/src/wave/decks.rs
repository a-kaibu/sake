//! 開いた WAVE の装置の表。

use kome::ThreadId;
use sake_ordered::BTreeMap;
use sake_save::Save;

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

/// WAVE の装置の全て。
#[derive(Debug, Default, Save)]
pub struct WaveDecks {
    /// 装置の番号から装置へ。
    decks: BTreeMap<u32, Deck>,
}

impl WaveDecks {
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
}

#[cfg(test)]
mod tests;
