//! DNS_RECORD の中身と、ヒープへの置き方。

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_winapi::word::Word;

/// 持ち主の名前を持つレコードの旗。
const OWNS_NAME: u32 = 0x2000;
/// DNS_RECORD の先頭の欄の大きさ (pNext、pName の後に 16 バイトの数の欄)。
fn head_size(width: Word) -> usize {
    pointer_size(width).saturating_mul(2).saturating_add(16)
}

fn pointer_size(width: Word) -> usize {
    sake_num::host_len(width.size())
}

/// 番地の幅の番地の値。
fn address_bytes(width: Word, address: u32) -> Vec<u8> {
    match width {
        Word::Narrow => address.to_le_bytes().to_vec(),
        Word::Wide => u64::from(address).to_le_bytes().to_vec(),
    }
}

/// 名前の版。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    /// UTF-16。
    Wide,
    /// UTF-8 (電文のバイトのまま)。
    Utf8,
}

impl Charset {
    /// レコードの旗の文字の版の欄。
    const fn flag(self) -> u32 {
        match self {
            Charset::Wide => 1 << 3,
            Charset::Utf8 => 2 << 3,
        }
    }
}

/// 電文の節。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// 答え。
    Answer,
    /// 権威。
    Authority,
    /// 追加。
    Additional,
}

impl Section {
    const fn flag(self) -> u32 {
        match self {
            Section::Answer => 1,
            Section::Authority => 2,
            Section::Additional => 3,
        }
    }
}

/// データの欄の一つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// そのまま置くバイト。
    Bytes(Vec<u8>),
    /// 後ろに置くバイトを指す番地。
    Pointer {
        /// 指す先 (文字列は終わりの 0 を含む)。
        bytes: Vec<u8>,
        /// wDataLength に指す先の大きさを含める。
        counted: bool,
    },
    /// NULL の番地。
    Null,
}

impl Item {
}

/// レコードの旗に足す印。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// 型の分かるレコード。
    Typed,
    /// 電文のバイトのまま。
    Raw,
    /// TKEY と TSIG。
    Keyed,
}

impl Mark {
    const fn flag(self) -> u32 {
        match self {
            Mark::Typed => 0,
            Mark::Raw => 0x1_0000,
            Mark::Keyed => 0x1000,
        }
    }
}

/// レコード一つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// 持ち主の名前 (版の並びで終わりの 0 を含む)。型 0 は無い。
    pub name: Option<Vec<u8>>,
    /// 型。
    pub kind: u16,
    /// 節。
    pub section: Section,
    /// 寿命。
    pub ttl: u32,
    /// クラス (dwReserved の欄)。
    pub class: u16,
    /// 旗の印。
    pub mark: Mark,
    /// 版。
    pub charset: Charset,
    /// データの欄。
    pub items: Vec<Item>,
}

impl Record {
    /// wDataLength の値。
    ///
    /// # 契約
    /// - 後: データの欄の大きさに、数える指す先の大きさを足したもの (16 ビットに収まらなければ下位) @test(blocks_hold_their_own_pointers)
    #[must_use]
    pub fn data_length(&self, width: Word) -> u16 {
        let mut total = self.data(width).bytes.len();
        for item in &self.items {
            if let Item::Pointer { bytes, counted: true } = item {
                total = total.saturating_add(bytes.len());
            }
        }
        u16::clamped(total)
    }

    /// レコードと指す先を一続きに置く大きさ。
    ///
    /// # 契約
    /// - 後: [`Record::block`] の長さ @test(blocks_hold_their_own_pointers)
    #[must_use]
    pub fn block_length(&self, width: Word) -> usize {
        self.data(width).block_length(self.name.as_deref())
    }

    /// データの欄のバイトと番地の欄。
    fn data(&self, width: Word) -> Data {
        let size = pointer_size(width);
        // 32 ビットの項目は詰めて置いてある。x64 の番地の欄と構造体の終わりは 8 バイトに揃う
        let align = match width {
            Word::Narrow => 1,
            Word::Wide => size,
        };
        let mut bytes: Vec<u8> = Vec::new();
        let mut pointers = Vec::new();
        for item in &self.items {
            match item {
                Item::Bytes(inline) => bytes.extend_from_slice(inline),
                Item::Pointer { bytes: pointee, .. } => {
                    bytes.resize(bytes.len().next_multiple_of(align.max(1)), 0);
                    pointers.push((bytes.len(), Some(pointee.clone())));
                    bytes.resize(bytes.len().saturating_add(size), 0);
                }
                Item::Null => {
                    bytes.resize(bytes.len().next_multiple_of(align.max(1)).saturating_add(size), 0);
                }
            }
        }
        // 番地の欄を持つ型の構造体は番地の幅に揃う
        if self.items.iter().any(|item| !matches!(item, Item::Bytes(_))) {
            bytes.resize(bytes.len().next_multiple_of(align.max(1)), 0);
        }
        Data { bytes, pointers, width }
    }

    /// 番地 `at` に置くレコードのバイト。`next` は pNext の値。
    ///
    /// # 契約
    /// - 後: 番地の欄は、同じ並びの中の指す先を指す @test(blocks_hold_their_own_pointers) @test(sake::guests dnsextract::the_default_host_matches_windows)
    #[must_use]
    pub fn block(&self, placement: Placement, width: Word) -> Vec<u8> {
        let flags = self.section.flag() | self.charset.flag() | self.mark.flag();
        let head = Head { kind: self.kind, length: self.data_length(width), flags, ttl: self.ttl, reserved: u32::from(self.class) };
        assemble(head, &self.data(width), self.name.as_deref(), None, placement)
    }
}

/// レコードの先頭の欄。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Head {
    pub(super) kind: u16,
    pub(super) length: u16,
    /// 持ち主の名前の印を除く旗。
    pub(super) flags: u32,
    pub(super) ttl: u32,
    pub(super) reserved: u32,
}

/// データの欄と、番地の欄が指す先。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data {
    /// データの欄 (番地の欄は置くときに書く)。
    pub bytes: Vec<u8>,
    /// 番地の欄の位置と指す先 (NULL なら `None`)。
    pub pointers: Vec<(usize, Option<Vec<u8>>)>,
    /// 番地の欄の幅。
    pub width: Word,
}

impl Data {
    /// ブロックの中の持ち主の名前の位置。データと指す先の後ろ。
    pub(super) fn name_offset(&self) -> usize {
        let mut at = head_size(self.width).saturating_add(self.bytes.len());
        for (_, pointee) in &self.pointers {
            if let Some(pointee) = pointee {
                at = at.saturating_add(pointee.len());
            }
        }
        at
    }

    /// ブロックの大きさ。
    pub(super) fn block_length(&self, name: Option<&[u8]>) -> usize {
        let mut at = self.name_offset();
        if let Some(name) = name {
            at = at.saturating_add(name.len());
        }
        at.max(head_size(self.width).saturating_add(pointer_size(self.width)))
    }
}

/// レコードのブロック。`name` は置く持ち主の名前、`shared` はすでに置かれた名前の番地。
pub(super) fn assemble(head: Head, data: &Data, name: Option<&[u8]>, shared: Option<u32>, Placement { at, next }: Placement) -> Vec<u8> {
    let inline = head_size(data.width).saturating_add(data.bytes.len());
    let mut bytes = data.bytes.clone();
    let mut tail: Vec<u8> = Vec::new();
    for (position, pointee) in &data.pointers {
        let address = match pointee {
            Some(pointee) => {
                let offset = inline.saturating_add(tail.len());
                tail.extend_from_slice(pointee);
                at.wrapping_add(u32::clamped(offset))
            }
            None => 0,
        };
        if let Some(slot) = bytes.get_mut(*position..position.saturating_add(pointer_size(data.width))) {
            slot.copy_from_slice(&address_bytes(data.width, address));
        }
    }
    let (address, owned) = match name {
        Some(name) => {
            let offset = inline.saturating_add(tail.len());
            tail.extend_from_slice(name);
            (at.wrapping_add(u32::clamped(offset)), OWNS_NAME)
        }
        None => (shared.absent(Absent::Unset, 0), 0),
    };
    let size = data.block_length(name);
    let mut block = Vec::with_capacity(size);
    block.extend(address_bytes(data.width, next));
    block.extend(address_bytes(data.width, address));
    block.extend_from_slice(&head.kind.to_le_bytes());
    block.extend_from_slice(&head.length.to_le_bytes());
    block.extend_from_slice(&(head.flags | owned).to_le_bytes());
    block.extend_from_slice(&head.ttl.to_le_bytes());
    block.extend_from_slice(&head.reserved.to_le_bytes());
    block.extend(bytes);
    block.extend(tail);
    block.resize(size, 0);
    block
}

/// レコードを置く番地。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// レコードの番地。
    pub at: u32,
    /// 次のレコードの番地 (無ければ 0)。
    pub next: u32,
}
