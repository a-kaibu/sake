//! ディレクトリの中身と、その列挙の順番。
//!
//! 順番と位置は Linux 6.14 からの tmpfs (fs/libfs.c の offset_readdir) の通り: 名前は付けたのが新しい順に並び、位置は名前ごとの
//! 番号で、付けた順に 3 から増える。0 は `.`、1 は `..`、2 は最も新しい名前を指す。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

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

/// APFS が名前を並べる値 ("Apple File System Reference" の j_drec_hashed_key_t): 比べる形の文字を 32 ビットずつ並べた
/// CRC-32C の下の 22 ビット。
pub(crate) fn hash(name: &Name) -> u32 {
    let step = |crc: u32, byte: u8| (0..8).fold(crc ^ u32::from(byte), |crc, _| if crc & 1 == 1 { (crc >> 1) ^ 0x82F6_3B78 } else { crc >> 1 });
    // (比べる形は UTF-8。UTF-8 でない並びは APFS の名前にならない)
    let characters = name.bytes().utf8_chunks().flat_map(|chunk| chunk.valid().chars());
    characters.flat_map(|character| u32::from(character).to_le_bytes()).fold(u32::MAX, step) & 0x3F_FFFF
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
    /// macOS の読み手が止まった回数と、止まった位置ごとの、最後に返した名前。
    stops: i64,
    stopped: BTreeMap<i64, Name>,
}

impl Directory {
    /// `parent` の中の、空のディレクトリ。
    pub(crate) const fn new(parent: NodeId) -> Directory {
        Directory { entries: BTreeMap::new(), places: BTreeMap::new(), turns: BTreeMap::new(), next: SMALLEST, turn: 0, parent, directories: 0, lost: None, stops: 0, stopped: BTreeMap::new() }
    }

    /// 名前の指すもの。
    pub(crate) fn entry(&self, name: &Name) -> Option<NodeId> {
        self.entries.get(name).map(|entry| entry.node)
    }

    /// 名前の、位置の番号。
    pub(crate) fn place(&self, name: &Name) -> Option<i64> {
        self.entries.get(name).map(|entry| entry.place)
    }

    /// 名前が一つも無いか。
    pub(crate) const fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 名前の数。
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// 名前の指すものの全て。
    pub(crate) fn nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.entries.values().map(|entry| entry.node)
    }

    /// 名前の、置き場所に書かれた綴り。
    pub(crate) fn spelled(&self, name: &Name) -> Option<&[u8]> {
        self.entries.get_key_value(name).map(|(known, _)| known.spelled())
    }

    /// `node` を指す名前。
    pub(crate) fn name_of(&self, node: NodeId) -> Option<&Name> {
        self.entries.iter().find(|(_, entry)| entry.node == node).map(|(name, _)| name)
    }

    /// macOS の列挙の順 (名前のハッシュの順) の、全ての名前と指すもの。
    pub(crate) fn hashed(&self) -> Vec<((u32, &Name), NodeId)> {
        let mut all: Vec<_> = self.entries.iter().map(|(name, entry)| ((hash(name), name), entry.node)).collect();
        all.sort_by_key(|(order, _)| *order);
        all
    }

    /// 位置 `position` で止まった読み手が、最後に受け取った名前。
    pub(crate) fn stopped_after(&self, position: i64) -> Option<&Name> {
        self.stopped.get(&position)
    }

    /// 読み手が `count` 個の名前の後で止まった。続きの位置を返す: 上の 32 ビットが止まった回数。
    pub(crate) fn stop(&mut self, count: i64, last: Option<Name>) -> i64 {
        self.stops = self.stops.saturating_add(1);
        let position = self.stops.saturating_mul(1 << 32) | count;
        if let Some(name) = last {
            self.stopped.insert(position, name);
        }
        position
    }

    /// 名前を付ける。`place` は、置き換えた名前の位置。
    #[flux_rs::spec(fn(&mut Self, Name, NodeId, Option<i64>))]
    pub(crate) fn insert(&mut self, name: Name, node: NodeId, place: Option<i64>) {
        let place = place.absent_with(Absent::Omitted, || {
            let place = self.next;
            self.next = place.saturating_add(1);
            place
        });
        let turn = self.turn;
        self.turn = turn.saturating_add(1);
        self.places.insert(place, turn);
        self.turns.insert(turn, name.clone());
        // (置き換えるときは、綴りも新しいものにする)
        self.entries.remove(&name);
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
    pub(crate) fn from(&self, at: i64) -> Option<(i64, &Name, NodeId)> {
        let marked = self.places.range(..=at).next_back().and_then(|(_, turn)| self.turns.get(turn));
        let name = marked.or_else(|| self.turns.last_key_value().map(|(_, name)| name))?;
        self.entries.get(name).map(|entry| (entry.place, name, entry.node))
    }

    /// 位置 `at` の名前の、次の位置。
    pub(crate) fn after(&self, at: i64) -> i64 {
        let older = self.places.get(&at).and_then(|turn| self.turns.range(..*turn).next_back());
        older.and_then(|(_, name)| self.place(name)).absent(Absent::PastEnd, END)
    }
}
