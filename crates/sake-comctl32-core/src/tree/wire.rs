//! 木の一覧の ANSI の構造体の並び (TVITEMA・TVINSERTSTRUCTA・NMTREEVIEWA・NMTVDISPINFOA・NMTVKEYDOWN)。番地の欄 (ハンドル、
//! 文字列、LPARAM) は、プログラムの幅 ([`Word`]) で 4 か 8 バイト。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::word::Word;

use super::ItemId;

mod layout;

pub use layout::ItemLayout;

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

/// LPSTR_TEXTCALLBACK (下の 32 ビット)。
pub const TEXT_CALLBACK: u32 = u32::MAX;

/// TVITEMA。番地と大きさの欄は下の 32 ビットで、`param` だけは全ての幅を持つ。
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
    pub param: u64,
}

/// NMHDR と、送り先の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// hwndFrom。
    pub from: u32,
    /// idFrom。
    pub id: u32,
    /// code。
    pub code: u32,
    /// 送り先の番地の幅。
    pub word: Word,
}

/// 構造体を欄の順に組む。番地の欄は、幅の境目に揃える。
struct Builder {
    bytes: Vec<u8>,
    word: Word,
}

impl Builder {
    const fn new(word: Word) -> Self {
        Self { bytes: Vec::new(), word }
    }

    fn word32(mut self, value: u32) -> Self {
        self.bytes.extend_from_slice(&value.to_le_bytes());
        self
    }

    /// 番地の欄のバイト数。
    const fn width(&self) -> usize {
        match self.word {
            Word::Narrow => 4,
            Word::Wide => 8,
        }
    }

    /// 番地の幅の欄。
    fn pointer(mut self, value: u64) -> Self {
        self = self.aligned();
        let bytes = value.to_le_bytes();
        let width = self.width();
        self.bytes.extend(bytes.iter().take(width));
        self
    }

    /// 番地の幅の境目まで 0 を足す。
    fn aligned(mut self) -> Self {
        while !self.bytes.len().is_multiple_of(self.width()) {
            self.bytes.push(0);
        }
        self
    }

    fn item(self, item: Option<Item>) -> Self {
        let item = item.absent(Absent::Omitted, Item::default());
        let next = self.aligned().word32(item.mask).pointer(u64::from(item.item)).word32(item.state).word32(item.state_mask);
        next.pointer(u64::from(item.text)).word32(item.room).word32(item.image).word32(item.selected_image).word32(item.children).pointer(item.param)
    }

    fn header(self, header: Header) -> Self {
        self.pointer(u64::from(header.from)).pointer(u64::from(header.id)).word32(header.code).aligned()
    }

    fn done(self) -> Vec<u8> {
        self.bytes
    }
}

/// NMTREEVIEWA (ptDrag は 0)。
///
/// # 契約
/// - 後: ヘッダー、action、移る前と移る先の項目、点 @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn tree_notice(header: Header, action: u32, old: Option<Item>, new: Option<Item>) -> Vec<u8> {
    Builder::new(header.word).header(header).word32(action).item(old).item(new).word32(0).word32(0).aligned().done()
}

/// 引きずりの始まりの NMTREEVIEWA: 移る先の欄に引きずる項目、点に押した所。
///
/// # 契約
/// - 後: 大きさは [`tree_notice`] と同じで、点は ptDrag @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn drag_notice(header: Header, item: Item, at: Point<i32>) -> Vec<u8> {
    Builder::new(header.word).header(header).word32(0).item(None).item(Some(item)).word32(at.x.cast_unsigned()).word32(at.y.cast_unsigned()).aligned().done()
}

/// NMTVDISPINFOA。
///
/// # 契約
/// - 後: ヘッダーと項目 @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn display_notice(header: Header, item: Item) -> Vec<u8> {
    Builder::new(header.word).header(header).item(Some(item)).done()
}

/// NMTVKEYDOWN (ヘッダーの後に wVKey と flags を詰めて置く)。
///
/// # 契約
/// - 後: ヘッダーと 6 バイト @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn key_notice(header: Header, key: u16) -> Vec<u8> {
    let mut bytes = plain_notice(header);
    bytes.extend_from_slice(&key.to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes
}

/// NMHDR だけの知らせ (NM_SETFOCUS など)。
///
/// # 契約
/// - 後: NMHDR (32 ビットは 12 バイト、x64 は 24 バイト) @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn plain_notice(header: Header) -> Vec<u8> {
    Builder::new(header.word).header(header).done()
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
/// - 後: 32 ビットは 60 バイト、x64 は 96 バイト @test(tests::notifications_have_the_documented_size)
#[must_use]
pub fn custom_draw(header: Header, prepaint: Prepaint) -> Vec<u8> {
    let (width, height) = (prepaint.width.cast_unsigned(), prepaint.height.cast_unsigned());
    let head = Builder::new(header.word).header(header).word32(CDDS_PREPAINT).pointer(u64::from(prepaint.dc));
    let rect = head.word32(0).word32(0).word32(width).word32(height);
    rect.pointer(u64::from(header.from)).word32(0).pointer(0).word32(0).word32(0).word32(width).aligned().done()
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
