//! プログラムのメモリの TVITEMA の欄の位置。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::word::Word;

use super::Item;

/// TVITEMA の欄の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemLayout {
    /// hItem の位置。
    item: usize,
    /// state の位置。
    state: usize,
    /// pszText の位置。
    text: usize,
    /// cchTextMax の位置。
    room: usize,
    /// cChildren の位置。
    children: usize,
    /// lParam の位置。
    param: usize,
    /// 全体の大きさ。
    pub size: usize,
}

/// 32 ビットの並び。
const NARROW: ItemLayout = ItemLayout { item: 4, state: 8, text: 16, room: 20, children: 32, param: 36, size: 40 };
/// x64 の並び。
const WIDE: ItemLayout = ItemLayout { item: 8, state: 16, text: 24, room: 32, children: 44, param: 48, size: 56 };

/// `at` の 32 ビットの語。
fn word_at(raw: &[u8], at: usize) -> u32 {
    let bytes = raw.get(at..).and_then(<[u8]>::first_chunk::<4>);
    bytes.map(|bytes| u32::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0)
}

/// `at` へ語を書く。
fn set_word(raw: &mut [u8], at: usize, value: u32) {
    if let Some(bytes) = raw.get_mut(at..).and_then(<[u8]>::first_chunk_mut::<4>) {
        *bytes = value.to_le_bytes();
    }
}

impl ItemLayout {
    /// 幅 `word` の並び。
    ///
    /// # 契約
    /// - 後: 32 ビットは 40 バイト、x64 は 56 バイト @test(tests::items_round_trip)
    #[must_use]
    pub const fn of(word: Word) -> Self {
        match word {
            Word::Narrow => NARROW,
            Word::Wide => WIDE,
        }
    }

    /// `item` から始まる TVITEMA の cChildren の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットは 32、x64 は 44 バイト後ろ @test(tests::items_round_trip)
    #[must_use]
    pub const fn children_address(self, item: u32) -> u32 {
        item.wrapping_add(match self.size {
            56 => 44,
            _ => 32,
        })
    }

    /// バイト列 `raw` の項目。
    ///
    /// # 契約
    /// - 後: 番地と大きさの欄は下の 32 ビット、lParam は全ての幅 @test(tests::items_round_trip)
    #[must_use]
    pub fn read(self, raw: &[u8]) -> Item {
        let room = self.room;
        let low = word_at(raw, self.param);
        let high = if self.size == WIDE.size { word_at(raw, self.param.saturating_add(4)) } else { 0 };
        Item {
            mask: word_at(raw, 0),
            item: word_at(raw, self.item),
            state: word_at(raw, self.state),
            state_mask: word_at(raw, self.state.saturating_add(4)),
            text: word_at(raw, self.text),
            room: word_at(raw, room),
            image: word_at(raw, room.saturating_add(4)),
            selected_image: word_at(raw, room.saturating_add(8)),
            children: word_at(raw, self.children),
            param: u64::from(low) | (u64::from(high) << 32),
        }
    }

    /// 答えの欄 (mask、state、画像、子の印、lParam) を `raw` へ書く。呼び出し側の番地の欄は変えない。
    ///
    /// # 契約
    /// - 後: 他の欄は元のまま @test(tests::items_round_trip)
    pub fn write_answers(self, raw: &mut [u8], item: Item) {
        let room = self.room;
        set_word(raw, 0, item.mask);
        set_word(raw, self.state, item.state);
        set_word(raw, room.saturating_add(4), item.image);
        set_word(raw, room.saturating_add(8), item.selected_image);
        set_word(raw, self.children, item.children);
        let [p0, p1, p2, p3, p4, p5, p6, p7] = item.param.to_le_bytes();
        set_word(raw, self.param, u32::from_le_bytes([p0, p1, p2, p3]));
        if self.size == WIDE.size {
            set_word(raw, self.param.saturating_add(4), u32::from_le_bytes([p4, p5, p6, p7]));
        }
    }
}
