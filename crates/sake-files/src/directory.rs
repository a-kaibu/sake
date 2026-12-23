//! ディレクトリの中身と、その列挙の順番。
//!
//! 順番と位置は Linux 6.14 からの tmpfs (fs/libfs.c の offset_readdir) の通り: 名前は付けたのが新しい順に並び、位置は名前ごとの
//! 番号で、付けた順に 3 から増える。0 は `.`、1 は `..`、2 は最も新しい名前を指す。

use std::collections::BTreeMap;

use crate::name::Name;
use crate::tree::NodeId;

/// `..` の次の位置。どの名前の番号でもない。
pub(crate) const FIRST: i64 = 2;
/// 始めの名前の番号。
const SMALLEST: i64 = 3;
/// 全ての名前の後の位置 (符号つきの 32 ビットに収まる最も大きい位置)。
pub(crate) const END: i64 = 2_147_483_647;

/// 名前一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    node: NodeId,
    /// 位置の番号。
    place: i64,
    /// 付けた順。
    turn: u64,
}

/// ディレクトリの中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Directory {
    entries: BTreeMap<Name, Entry>,
    /// 位置の番号の名前の、付けた順。
    places: BTreeMap<i64, u64>,
    /// 付けた順の名前。
    turns: BTreeMap<u64, Name>,
    /// 次の名前の番号。
    next: i64,
    /// 次に付ける順。
    turn: u64,
    /// `..` の指すディレクトリ。消された後も指し続ける。
    pub(crate) parent: NodeId,
    /// 中のディレクトリの数。
    pub(crate) directories: u64,
    /// 消したときの名前。
    pub(crate) lost: Option<Name>,
}

impl Directory {
    /// `parent` の中の、空のディレクトリ。
    pub(crate) const fn new(parent: NodeId) -> Directory {
        Directory { entries: BTreeMap::new(), places: BTreeMap::new(), turns: BTreeMap::new(), next: SMALLEST, turn: 0, parent, directories: 0, lost: None }
    }

    /// 名前の指すもの。
    pub(crate) fn entry(&self, name: &Name) -> Option<NodeId> {
        self.entries.get(name).map(|entry| entry.node)
    }

    /// 名前の、位置の番号。
    #[flux_rs::spec(fn(&Self, &Name) -> Option<i64>)]
    pub(crate) fn place(&self, name: &Name) -> Option<i64> {
        self.entries.get(name).map(|entry| entry.place)
    }

    /// 名前が一つも無いか。
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 名前の数。
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// 名前の指すものの全て。
    pub(crate) fn nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.entries.values().map(|entry| entry.node)
    }

    /// `node` を指す名前。
    pub(crate) fn name_of(&self, node: NodeId) -> Option<&Name> {
        self.entries.iter().find(|(_, entry)| entry.node == node).map(|(name, _)| name)
    }

    /// 名前を付ける。`place` は、置き換えた名前の位置。
    #[flux_rs::spec(fn(&mut Self, Name, NodeId, Option<i64>))]
    pub(crate) fn insert(&mut self, name: Name, node: NodeId, place: Option<i64>) {
        let place = place.unwrap_or_else(|| {
            let place = self.next;
            self.next = place.saturating_add(1);
            place
        });
        let turn = self.turn;
        self.turn = turn.saturating_add(1);
        self.places.insert(place, turn);
        self.turns.insert(turn, name.clone());
        self.entries.insert(name, Entry { node, place, turn });
    }

    /// 名前を外す。
    pub(crate) fn remove(&mut self, name: &Name) -> Option<NodeId> {
        let entry = self.entries.remove(name)?;
        self.places.remove(&entry.place);
        self.turns.remove(&entry.turn);
        Some(entry.node)
    }

    /// 位置 `at` から列挙する、初めの名前。
    #[flux_rs::spec(fn(&Self, i64) -> Option<(i64, &Name, NodeId)>)]
    pub(crate) fn from(&self, at: i64) -> Option<(i64, &Name, NodeId)> {
        let marked = self.places.range(..=at).next_back().and_then(|(_, turn)| self.turns.get(turn));
        let name = marked.or_else(|| self.turns.last_key_value().map(|(_, name)| name))?;
        self.entries.get(name).map(|entry| (entry.place, name, entry.node))
    }

    /// 位置 `at` の名前の、次の位置。
    #[flux_rs::spec(fn(&Self, i64) -> i64)]
    pub(crate) fn after(&self, at: i64) -> i64 {
        let older = self.places.get(&at).and_then(|turn| self.turns.range(..*turn).next_back());
        older.and_then(|(_, name)| self.place(name)).unwrap_or(END)
    }
}
