//! DNS の電文から dnsapi のレコード (DNS_RECORD) を作る。
//!
//! 全て Windows 実機 (guest/dnsextract.golden) で測った。
//! - 電文の数 (質問・答え・権威・追加) はホストの並び (リトルエンディアン) で読む。
//! - 答えの節で失敗すればレコードは無い。権威と追加の節で失敗すれば、読み終えた節のレコードを渡す。
//! - 版が W のレコードの名前は UTF-8 から直す。直せない文字列 (TXT など) は ANSI の表で直し、直せない名前は失敗。
//! - 構造の分からない型は、電文のバイトをそのまま渡して旗に印を付ける。

use sake_kernel32_core::codepage::CodePage;

#[cfg(test)]
mod copy_tests;
#[cfg(test)]
mod tests;
mod rdata;
mod copy;
mod record;
mod shape;
mod view;
mod wire;

pub use copy::{Converting, Copied};
pub use record::{Charset, Data, Item, Mark, Placement, Record, Section};
pub use shape::{Comparing, MOST_STRINGS, Rule, Shape, Slot, Typed, head_length, shape};
pub use view::{Folding, Strings, Text, View, Weighted, decode, leftovers};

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
