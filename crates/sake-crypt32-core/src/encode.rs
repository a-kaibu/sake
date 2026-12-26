//! バイトの列を文字列にする書き方の決まり (`CryptBinaryToStringA`・`CryptBinaryToStringW`)。
//!
//! - 入れ物が足りないときにどこで切れるかは書式の部分ごとに決まる ([`Pieces`])。
//! - CRYPT_STRING_PERCENTESCAPE は BASE64 と見出しの書式の `+`・`/`・`=` を `%2B`・`%2F`・`%3D` にし、BASE64_ANY などでは何も変えない。

use sake_num::{Absent, OrAbsent as _};

use crate::base64::{self, Alphabet};
use crate::hex::{self, Columns};
use crate::{HASH_DATA, NO_CR, NO_CRLF, PERCENT_ESCAPE};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 字の列の始まる位置から数えた、行のバイトの欄の幅。
const BYTES_WIDTH: usize = 51;
/// 一行のバイトの数。
const LINE: usize = 16;

/// 書式を断る理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// 知らない書式か旗 (ERROR_INVALID_PARAMETER)。
    Parameter,
    /// 百分率にできない書式 (ERROR_INVALID_DATA)。
    Data,
}

/// 書式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// 見出しの間の Base64 (見出しの名前)。
    Header(&'static [u8]),
    Base64(Alphabet),
    Binary,
    /// 列に並べた十六進。
    Hex(Columns),
    /// 続けて書く十六進。
    HexRaw,
}

/// 書式と旗。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    form: Form,
    eol: &'static [u8],
    /// `+`・`/`・`=` を百分率の形にするか。
    escaped: bool,
}

/// 旗の語 `flags` の書式。
///
/// # 契約
/// - 拒む: 知らない書式か旗は [`Refused::Parameter`]、十六進 (HEX_ANY の他) と CRYPT_STRING_PERCENTESCAPE の組は [`Refused::Data`]
/// - 後: 下位の値の書式と、NOCRLF なら空・NOCR なら LF・他は CR LF の行の終わり @kani(crypt_encode_styles) @test(written_text_reads_back) @test(sake::guests cryptenc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (断るか書式を返すだけ)
pub const fn style(flags: u32) -> Result<Style, Refused> {
    let percent = flags & PERCENT_ESCAPE != 0;
    let format = flags & !(NO_CRLF | NO_CR | HASH_DATA | PERCENT_ESCAPE);
    let (form, escaped) = match format {
        0 => (Form::Header(b"CERTIFICATE"), percent),
        1 => (Form::Base64(Alphabet::Standard), percent),
        2 => (Form::Binary, false),
        3 => (Form::Header(b"NEW CERTIFICATE REQUEST"), percent),
        6 | 7 => (Form::Base64(Alphabet::Standard), false),
        8 => (Form::Hex(Columns { address: false, units: false }), false),
        9 => (Form::Header(b"X509 CRL"), percent),
        0xD => (Form::Base64(Alphabet::Url), false),
        4 | 5 | 0xA | 0xB | 0xC if percent => return Err(Refused::Data),
        4 | 5 | 0xA | 0xB => (Form::Hex(Columns { address: format >= 0xA, units: format & 1 != 0 }), false),
        0xC => (Form::HexRaw, false),
        _ => return Err(Refused::Parameter),
    };
    let eol: &[u8] = match (flags & NO_CRLF, flags & NO_CR) {
        (0, 0) => b"\r\n",
        (0, _) => b"\n",
        _ => b"",
    };
    Ok(Style { form, eol, escaped })
}

/// 入れ物が足りないときの、文字列の部分の切れ方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// 後ろの 0 まで入らなければ一つも書かない。書けば 0 を続ける。
    Whole,
    /// 入る字だけを書き、0 を続けない (Base64 の字)。
    Anywhere,
}

/// 文字列と、その部分の終わりと切れ方。
#[derive(Debug, Default)]
pub struct Pieces {
    text: Vec<u8>,
    ends: Vec<(usize, Cut)>,
}

impl Style {
    /// BINARY か (終わりの 0 が無い)。
    ///
    /// # 契約
    /// - 後: 書式が BINARY のときだけ真 @test(sake::guests cryptenc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    pub const fn is_binary(self) -> bool {
        matches!(self.form, Form::Binary)
    }
}

impl Pieces {
    /// 書いた文字列 (終わりの 0 を含まない)。
    ///
    /// # 契約
    /// - 後: 足した部分を順に繋いだ列 @test(written_text_reads_back)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    pub fn into_text(self) -> Vec<u8> {
        self.text
    }

    /// 全て書くのに要る大きさ (BINARY の他は終わりの 0 を含む)。
    ///
    /// # 契約
    /// - 後: 字数と、BINARY でなければ 1 @test(short_text_fits_the_buffer)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub fn needed(&self, style: Style) -> usize {
        self.text.len().saturating_add(usize::from(!style.is_binary()))
    }

    /// 部分 `text` を足す。
    ///
    /// # 契約
    /// - 後: 空でなければ文字列の後ろに足し、切れ方を覚えた @test(sake::guests cryptenc::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (足すだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8], Cut))]
    fn push(&mut self, text: &[u8], cut: Cut) {
        if !text.is_empty() {
            self.text.extend(text);
            self.ends.push((self.text.len(), cut));
        }
    }

    /// 足りない大きさ `capacity` の入れ物に書く字 (終わりの 0 も) と、返す長さ。
    ///
    /// # 契約
    /// - 後: 字は `capacity` 個まで。長さは `capacity` か、切れて良い部分が全て入っていれば終わりの 0 を含む長さ @kani(crypt_short_pieces) @test(short_text_fits_the_buffer) @test(sake::guests cryptenc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[must_use]
    pub fn short(&self, capacity: usize) -> (Vec<u8>, usize) {
        let mut placed = 0usize;
        let mut ended = false;
        let mut length = capacity;
        for &(end, cut) in &self.ends {
            match cut {
                Cut::Whole if end < capacity => (placed, ended) = (end, true),
                Cut::Whole => break,
                Cut::Anywhere if end <= capacity => {
                    (placed, ended) = (end, false);
                    length = self.text.len().saturating_add(1);
                }
                Cut::Anywhere => {
                    if placed < capacity {
                        (placed, ended) = (capacity, false);
                    }
                    break;
                }
            }
        }
        let mut bytes = self.text.get(..placed).absent_default(Absent::PastEnd).to_vec();
        if ended {
            bytes.push(0);
        }
        (bytes, length)
    }
}

/// `text` の `+`・`/`・`=` を百分率の形にした列。
///
/// # 契約
/// - 後: 三つの字は `%2B`・`%2F`・`%3D`、他はそのまま @test(sake::guests cryptenc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
fn percent_escaped(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for unit in text {
        match unit {
            b'+' => out.extend(b"%2B"),
            b'/' => out.extend(b"%2F"),
            b'=' => out.extend(b"%3D"),
            _ => out.push(*unit),
        }
    }
    out
}

/// `data` を書式 `style` で書いた文字列 (終わりの 0 を含まない)。
///
/// # 契約
/// - 後: 書式の文字列と、足りない入れ物での切れ方 @test(written_text_reads_back) @test(sake::guests cryptenc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[must_use]
pub fn pieces(data: &[u8], style: Style) -> Pieces {
    let mut out = Pieces::default();
    let base64 = |alphabet| {
        let text = base64::written(data, alphabet, style.eol);
        if style.escaped { percent_escaped(&text) } else { text }
    };
    match style.form {
        Form::Header(name) => {
            out.push(&[b"-----BEGIN ", name, b"-----"].concat(), Cut::Whole);
            out.push(style.eol, Cut::Whole);
            out.push(&base64(Alphabet::Standard), Cut::Anywhere);
            out.push(&[b"-----END ", name, b"-----"].concat(), Cut::Whole);
            out.push(style.eol, Cut::Whole);
        }
        Form::Base64(alphabet) => out.push(&base64(alphabet), Cut::Anywhere),
        Form::Binary => out.push(data, Cut::Whole),
        Form::HexRaw => {
            for byte in data {
                out.push(&hex::digits(*byte), Cut::Whole);
            }
            out.push(style.eol, Cut::Whole);
        }
        Form::Hex(columns) => hex_lines(&mut out, data, columns, style.eol),
    }
    out
}

/// 列に並べた十六進の行を `out` へ足す。
///
/// # 契約
/// - 後: 16 バイトごとの行。8 バイト目の後ろは空白が二つで、番地は 4 桁とタブ、字の列は [`BYTES_WIDTH`] の後ろに見える字と `.`。列の
///   無い書式で行の終わりが空なら、一行に空白一つで続ける @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: out
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Pieces, &[u8], Columns, &[u8]))]
fn hex_lines(out: &mut Pieces, data: &[u8], columns: Columns, eol: &[u8]) {
    let flat = eol.is_empty() && !columns.address && !columns.units;
    let mut lead = Vec::new();
    for (row, line) in data.chunks(LINE).enumerate() {
        if columns.address {
            lead.extend(format!("{:04x}\t", row.saturating_mul(LINE)).into_bytes());
        } else if flat && row > 0 {
            lead.push(b' ');
        }
        let mut width = 0usize;
        for (at, byte) in line.iter().enumerate() {
            let gap: &[u8] = match at {
                0 => b"",
                8 if !flat => b"  ",
                _ => b" ",
            };
            lead.extend(gap);
            lead.extend(hex::digits(*byte));
            width = width.saturating_add(gap.len()).saturating_add(2);
            out.push(&lead, Cut::Whole);
            lead.clear();
        }
        if columns.units {
            out.push(&vec![b' '; BYTES_WIDTH.saturating_sub(width)], Cut::Whole);
            let shown: Vec<u8> = line.iter().map(|byte| if matches!(byte, b' '..=b'~') { *byte } else { b'.' }).collect();
            out.push(&shown, Cut::Whole);
        }
        // 次の行が在れば、行の終わりはその行の始めと一緒に入るか切れるかする。
        lead.extend(eol);
    }
    out.push(&lead, Cut::Whole);
}
