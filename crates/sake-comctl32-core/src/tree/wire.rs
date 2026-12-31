//! 32 ビットの ANSI の構造体の語の並び (TVITEMA・TVINSERTSTRUCTA・NMTREEVIEWA・NMTVDISPINFOA・NMTVKEYDOWN)。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use super::ItemId;

/// TVITEMA の語の数。
pub const ITEM_WORDS: usize = 10;

/// TVIF_TEXT。
pub const MASK_TEXT: u32 = 0x0001;
/// TVIF_IMAGE。
pub const MASK_IMAGE: u32 = 0x0002;
/// TVIF_PARAM。
pub const MASK_PARAM: u32 = 0x0004;
/// TVIF_STATE。
pub const MASK_STATE: u32 = 0x0008;
/// TVIF_HANDLE。
pub const MASK_HANDLE: u32 = 0x0010;
/// TVIF_SELECTEDIMAGE。
pub const MASK_SELECTED_IMAGE: u32 = 0x0020;
/// TVIF_CHILDREN。
pub const MASK_CHILDREN: u32 = 0x0040;

/// LPSTR_TEXTCALLBACK。
pub const TEXT_CALLBACK: u32 = u32::MAX;

/// TVITEMA。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Item {
    /// mask。
    pub mask: u32,
    /// hItem。
    pub item: u32,
    /// state。
    pub state: u32,
    /// stateMask。
    pub state_mask: u32,
    /// pszText。
    pub text: u32,
    /// cchTextMax。
    pub room: u32,
    /// iImage。
    pub image: u32,
    /// iSelectedImage。
    pub selected_image: u32,
    /// cChildren。
    pub children: u32,
    /// lParam。
    pub param: u32,
}

impl Item {
    /// # 契約
    /// - 後: 10 語を欄の順に @test(tests::items_round_trip)
    #[must_use]
    pub const fn from_words(words: [u32; ITEM_WORDS]) -> Self {
        let [mask, item, state, state_mask, text, room, image, selected_image, children, param] = words;
        Self { mask, item, state, state_mask, text, room, image, selected_image, children, param }
    }

    /// # 契約
    /// - 後: [`Item::from_words`] の逆 @test(tests::items_round_trip)
    #[must_use]
    pub const fn words(self) -> [u32; ITEM_WORDS] {
        [self.mask, self.item, self.state, self.state_mask, self.text, self.room, self.image, self.selected_image, self.children, self.param]
    }
}

/// 知らせの項目。`None` は全ての欄が 0。
#[must_use]
fn shown(item: Option<Item>) -> [u32; ITEM_WORDS] {
    item.map(Item::words).absent(Absent::Omitted, [0; ITEM_WORDS])
}

/// NMHDR。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// hwndFrom。
    pub from: u32,
    /// idFrom。
    pub id: u32,
    /// code。
    pub code: u32,
}

/// 語の並びをリトルエンディアンのバイトにする。
fn bytes(words: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(words.len().saturating_mul(4));
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

/// NMTREEVIEWA (ptDrag は 0)。
///
/// # 契約
/// - 後: ヘッダー、action、移る前と移る先の項目、点の 26 語 @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn tree_notice(header: Header, action: u32, old: Option<Item>, new: Option<Item>) -> Vec<u8> {
    let mut words = vec![header.from, header.id, header.code, action];
    words.extend_from_slice(&shown(old));
    words.extend_from_slice(&shown(new));
    words.extend_from_slice(&[0, 0]);
    bytes(&words)
}

/// 引きずりの始まりの NMTREEVIEWA: 移る先の欄に引きずる項目、点に押した所。
///
/// # 契約
/// - 後: 26 語で、最後の 2 語が点 @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn drag_notice(header: Header, item: Item, at: Point<i32>) -> Vec<u8> {
    let mut words = vec![header.from, header.id, header.code, 0];
    words.extend_from_slice(&shown(None));
    words.extend_from_slice(&item.words());
    words.extend_from_slice(&[at.x.cast_unsigned(), at.y.cast_unsigned()]);
    bytes(&words)
}

/// NMTVDISPINFOA。
///
/// # 契約
/// - 後: ヘッダーと項目の 13 語 @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn display_notice(header: Header, item: Item) -> Vec<u8> {
    let mut words = vec![header.from, header.id, header.code];
    words.extend_from_slice(&item.words());
    bytes(&words)
}

/// NMTVKEYDOWN (ヘッダーの後に wVKey と flags を詰めて置く)。
///
/// # 契約
/// - 後: 18 バイト @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn key_notice(header: Header, key: u16) -> Vec<u8> {
    let mut bytes = bytes(&[header.from, header.id, header.code]);
    bytes.extend_from_slice(&key.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes
}

/// NMHDR だけの知らせ (NM_SETFOCUS など)。
///
/// # 契約
/// - 後: 3 語 @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn plain_notice(header: Header) -> Vec<u8> {
    bytes(&[header.from, header.id, header.code])
}

/// NM_CUSTOMDRAW の描き始めの段階。
const CDDS_PREPAINT: u32 = 1;

/// 描き始めの知らせに載せる、描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prepaint {
    /// 描く DC。
    pub dc: u32,
    /// クライアントの幅。
    pub width: i32,
    /// クライアントの高さ。
    pub height: i32,
}

/// NM_CUSTOMDRAW の NMTVCUSTOMDRAW (描き始め)。dwItemSpec と iLevel は Windows では前の値が残るので、記録の通り窓と
/// クライアントの幅を置く。
///
/// # 契約
/// - 後: 15 語 @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn custom_draw(header: Header, prepaint: Prepaint) -> Vec<u8> {
    let (width, height) = (prepaint.width.cast_unsigned(), prepaint.height.cast_unsigned());
    bytes(&[header.from, header.id, header.code, CDDS_PREPAINT, prepaint.dc, 0, 0, width, height, header.from, 0, 0, 0, 0, width])
}

/// 項目の番号をハンドルの語にする (無い項目は 0)。
///
/// # 契約
/// - 後: 項目の番号か 0 @test(tests::items_round_trip)
#[must_use]
pub fn handle(item: Option<ItemId>) -> u32 {
    item.map(|item| item.0).absent(Absent::NotFound, 0)
}

#[cfg(test)]
mod tests;
