//! DNS_RECORD の中身と、ヒープへの置き方。

use sake_num::{Absent, Clamped as _, OrAbsent as _};

/// 持ち主の名前を持つレコードの旗。
const OWNS_NAME: u32 = 0x2000;
/// DNS_RECORD の先頭の欄の大きさ (32 ビット)。
const HEAD: usize = 24;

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
    /// データの欄での大きさ。
    const fn inline_length(&self) -> usize {
        match self {
            Item::Bytes(bytes) => bytes.len(),
            Item::Pointer { .. } | Item::Null => 4,
        }
    }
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
    pub fn data_length(&self) -> u16 {
        let mut total = 0usize;
        for item in &self.items {
            total = total.saturating_add(item.inline_length());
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
    pub fn block_length(&self) -> usize {
        let mut at = HEAD;
        for item in &self.items {
            at = at.saturating_add(item.inline_length());
        }
        for blob in self.pointed().chain(self.name.iter().map(Vec::as_slice)) {
            at = at.saturating_add(blob.len());
        }
        at.max(HEAD.saturating_add(4))
    }

    fn pointed(&self) -> impl Iterator<Item = &[u8]> {
        self.items.iter().filter_map(|item| match item {
            Item::Pointer { bytes, .. } => Some(bytes.as_slice()),
            Item::Bytes(_) | Item::Null => None,
        })
    }

    /// 番地 `at` に置くレコードのバイト。`next` は pNext の値。
    ///
    /// # 契約
    /// - 後: 番地の欄は、同じ並びの中の指す先を指す @test(blocks_hold_their_own_pointers) @test(sake::guests dnsextract::the_default_host_matches_windows)
    #[must_use]
    pub fn block(&self, Placement { at, next }: Placement) -> Vec<u8> {
        let mut inline = HEAD;
        for item in &self.items {
            inline = inline.saturating_add(item.inline_length());
        }
        let mut tail: Vec<u8> = Vec::new();
        // 指す先を足して、その番地を返す。
        let mut place = |blob: &[u8]| {
            let offset = inline.saturating_add(tail.len());
            tail.extend_from_slice(blob);
            at.wrapping_add(u32::clamped(offset))
        };
        let mut data = Vec::new();
        for item in &self.items {
            match item {
                Item::Bytes(bytes) => data.extend_from_slice(bytes),
                Item::Pointer { bytes, .. } => data.extend_from_slice(&place(bytes).to_le_bytes()),
                Item::Null => data.extend_from_slice(&[0; 4]),
            }
        }
        // 持ち主の名前はデータの指す先の後ろ。
        let name = self.name.as_ref().map(|name| place(name));
        let owned = if name.is_some() { OWNS_NAME } else { 0 };
        let name = name.absent(Absent::Unset, 0);
        let flags = owned | self.section.flag() | self.charset.flag() | self.mark.flag();
        let mut block = Vec::with_capacity(self.block_length());
        block.extend_from_slice(&next.to_le_bytes());
        block.extend_from_slice(&name.to_le_bytes());
        block.extend_from_slice(&self.kind.to_le_bytes());
        block.extend_from_slice(&self.data_length().to_le_bytes());
        block.extend_from_slice(&flags.to_le_bytes());
        block.extend_from_slice(&self.ttl.to_le_bytes());
        block.extend_from_slice(&u32::from(self.class).to_le_bytes());
        block.extend(data);
        block.extend(tail);
        block.resize(self.block_length(), 0);
        block
    }
}

/// レコードを置く番地。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// レコードの番地。
    pub at: u32,
    /// 次のレコードの番地 (無ければ 0)。
    pub next: u32,
}
