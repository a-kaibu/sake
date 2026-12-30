//! 尋ねる方法の試験が使う、表とゲストのメモリ。

use sake_ordered::BTreeMap;

use super::Kind;
use crate::faces::Face;
use crate::lives::Objects;

/// 尋ねる相手の面。
pub(super) const THIS: u32 = 0x1000;
/// 出力先。
pub(super) const OUT: u32 = 0x2000;
/// 出力先の後ろの、長さを渡す語。
pub(super) const ROOM: u32 = 0x3000;

/// `kind` を面 [`THIS`] に持つ表。
pub(super) fn table(kind: Kind) -> Objects<Kind> {
    let mut objects = Objects::default();
    let id = objects.place(kind, Vec::new(), Vec::new()).expect("オブジェクト");
    objects.show(id, Face::Main, THIS).expect("面");
    objects
}

/// 書ける番地を [`OUT`] と [`ROOM`] に持つメモリ。0xAA は書かれなかった所の印。
pub(super) fn memory(room: u32) -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (0..400).map(|at| (OUT.checked_add(at).expect("番地"), 0xAA)).collect();
    for (at, byte) in (ROOM..).zip(room.to_le_bytes()) {
        memory.insert(at, byte);
    }
    memory
}

/// [`OUT`] から書かれた語。
pub(super) fn words(memory: &BTreeMap<u32, u8>) -> Vec<u32> {
    let bytes: Vec<u8> = memory.range(OUT..ROOM).map(|(_, byte)| *byte).collect();
    let mut words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    while words.last() == Some(&0xAAAA_AAAA) {
        words.pop();
    }
    words
}
