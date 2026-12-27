//! DNS の電文から dnsapi のレコード (DNS_RECORD) を作る。
//!
//! 全て Windows 実機 (guest/dnsextract.golden) で測った。
//! - 電文の数 (質問・答え・権威・追加) はホストの並び (リトルエンディアン) で読む。
//! - 答えの節で失敗すればレコードは無い。権威と追加の節で失敗すれば、読み終えた節のレコードを渡す。
//! - 版が W のレコードの名前は UTF-8 から直す。直せない文字列 (TXT など) は ANSI の表で直し、直せない名前は失敗。
//! - 構造の分からない型は、電文のバイトをそのまま渡して旗に印を付ける。

use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, Clamped as _, OrAbsent as _};

#[cfg(test)]
mod tests;
mod rdata;

/// ERROR_INVALID_DATA。
pub const INVALID_DATA: u32 = 13;
/// ERROR_OUTOFMEMORY (W の版が持ち主の名前を直せないとき)。
pub const OUT_OF_MEMORY: u32 = 14;
/// ERROR_INVALID_PARAMETER。
pub const INVALID_PARAMETER: u32 = 87;
/// DNS_ERROR_RCODE_FORMAT_ERROR の前の番号 (答えの番号に足す)。
pub const RCODE_BASE: u32 = 9000;
/// DNS_ERROR_RCODE_NAME_ERROR。
pub const NAME_ERROR: u32 = 9003;
/// DNS_INFO_NO_RECORDS。
pub const NO_RECORDS: u32 = 9501;
/// DNS_ERROR_BAD_PACKET。
pub const BAD_PACKET: u32 = 9502;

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

/// 電文から作ったもの。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extraction {
    /// DNS_STATUS。
    pub status: u32,
    /// レコード (空なら出力先へ NULL を書く)。
    pub records: Vec<Record>,
    /// 最後のエラー (書き換えるときだけ)。
    pub last_error: Option<LastError>,
}

/// 読む途中で残す最後のエラー。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastError {
    /// ERROR_INVALID_PARAMETER (空の文字列を W に直した)。
    EmptyText,
    /// ERROR_NO_UNICODE_TRANSLATION。
    NoTranslation,
    /// ERROR_INVALID_DATA (WKS)。
    InvalidData,
}

/// 電文を読んだ結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// 12 バイト以下の電文 (ERROR_INVALID_PARAMETER で出力先に触れない)。
    Short,
    /// ANSI の表で直せない文字列があった。
    Unconvertible,
    /// 読み終えた。
    Done(Extraction),
}

/// 電文 `message` を版 `charset` のレコードにする。`ansi` は ANSI の文字列を UTF-16 にする。
///
/// # 契約
/// - 拒む: 12 バイト以下の電文は [`Outcome::Short`]、`ansi` が `None` を返せば [`Outcome::Unconvertible`]
/// - 後: 応答の番号が 0 と 3 の他はレコードの無い 9000 + 番号、番号 3 はレコードのある 9003、答えの無い応答は権威があれば
///   9501、無ければ 9502 @test(never_panics_and_keeps_sections_in_order) @test(sake::guests dnsextract::the_default_host_matches_windows)
#[must_use]
pub fn extract(message: &[u8], charset: Charset, ansi: CodePage) -> Outcome {
    if message.len() <= 12 {
        return Outcome::Short;
    }
    let Some(head) = message.first_chunk::<12>() else { return Outcome::Short };
    let [_, _, flags, rcode, q0, q1, a0, a1, n0, n1, r0, r1] = *head;
    let rcode = u32::from(rcode & 0x0F);
    let count = |low, high| usize::from(u16::from_le_bytes([low, high]));
    if rcode != 0 && rcode != 3 {
        return Outcome::Done(Extraction { status: RCODE_BASE.saturating_add(rcode), records: Vec::new(), last_error: None });
    }
    let mut reader = rdata::Reader { message, at: 12, charset, ansi, last_error: None, unconvertible: false };
    let mut records = Vec::new();
    let status = reader.sections(count(q0, q1), [count(a0, a1), count(n0, n1), count(r0, r1)], &mut records);
    let status = match status {
        Err(status) => status,
        Ok(()) if rcode == 3 => NAME_ERROR,
        Ok(()) if flags & 0x80 != 0 && count(a0, a1) == 0 => {
            if count(n0, n1) == 0 {
                BAD_PACKET
            } else {
                NO_RECORDS
            }
        }
        Ok(()) => 0,
    };
    if reader.unconvertible {
        return Outcome::Unconvertible;
    }
    Outcome::Done(Extraction { status, records, last_error: reader.last_error })
}
