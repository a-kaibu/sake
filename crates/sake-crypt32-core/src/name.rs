//! 証明書の名前 (X.501 の Name) を、CertNameToStrW と CertGetNameStringW の文字列にする。
//!
//! Windows 実機の値は guest/sigcert.golden。

use sake_num::{Absent, Clamped, OrAbsent as _};

use crate::der::{OID, Reader, SEQUENCE, SET, oid_text};

#[cfg(test)]
mod tests;

/// CERT_SIMPLE_NAME_STR。
const SIMPLE: u32 = 1;
/// CERT_OID_NAME_STR。
const OIDS: u32 = 2;
/// CERT_X500_NAME_STR。
const X500: u32 = 3;
/// CERT_NAME_STR_SEMICOLON_FLAG。
const SEMICOLON: u32 = 0x4000_0000;
/// CERT_NAME_STR_CRLF_FLAG。
const CRLF: u32 = 0x0800_0000;
/// CERT_NAME_STR_REVERSE_FLAG。
const REVERSE: u32 = 0x0200_0000;
/// CERT_NAME_ISSUER_FLAG。
pub const ISSUER_FLAG: u32 = 1;

/// 書く文字の一切れ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// CERT_OID_NAME_STR の番号の見出し (入り切らなければ丸ごと飛ばす)。
    Numbered(String),
    /// 名前の見出しと他の文字 (入り切らなければ切り詰める)。
    Text(String),
}

/// 書く文字列。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Written(pub Vec<Piece>);

impl Written {
    fn plain(text: String) -> Self {
        Self(vec![Piece::Text(text)])
    }

    fn pieces(&self) -> impl Iterator<Item = (&str, bool)> {
        self.0.iter().map(|piece| match piece {
            Piece::Numbered(text) => (text.as_str(), true),
            Piece::Text(text) => (text.as_str(), false),
        })
    }

    /// 全ての文字。
    #[must_use]
    pub fn full(&self) -> String {
        self.pieces().map(|(text, _)| text).collect()
    }

    /// 全てを書くのに要る長さ (NUL を含む単位の数)。
    #[must_use]
    pub fn needed(&self) -> u32 {
        let count: usize = self.pieces().map(|(text, _)| text.encode_utf16().count()).fold(0, usize::saturating_add);
        u32::clamped(count.saturating_add(1))
    }

    /// 長さ `room` (単位) の入れ物に書く UTF-16 の単位と NUL。入り切らない番号の見出し (CERT_OID_NAME_STR) は飛ばし、他の文字は切り詰める
    /// (Windows 実機、guest/sigcert.golden の oid_name)。長さ 0 の入れ物には何も書かない。
    #[must_use]
    pub fn fitted(&self, room: u32) -> Vec<u16> {
        let room = usize::clamped(room);
        let Some(body) = room.checked_sub(1) else { return Vec::new() };
        let mut units = Vec::new();
        for (text, whole) in self.pieces() {
            let left = body.saturating_sub(units.len());
            if whole && text.encode_utf16().count() > left {
                continue;
            }
            units.extend(text.encode_utf16().take(left));
        }
        units.push(0);
        units
    }
}

/// 属性一つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// 属性の OID。
    pub oid: String,
    /// 値の文字。
    pub value: String,
}

/// 名前 `name` (DER の全体) の属性。複数の値の組と、読み方を測っていない文字の型は `None`。
#[must_use]
pub fn entries(name: &[u8]) -> Option<Vec<Entry>> {
    let mut list = Reader::new(Reader::new(name).expect(SEQUENCE)?.body);
    let mut found = Vec::new();
    while !list.is_empty() {
        let mut set = Reader::new(list.expect(SET)?.body);
        let mut pair = Reader::new(set.expect(SEQUENCE)?.body);
        if !set.is_empty() {
            return None;
        }
        let oid = oid_text(pair.expect(OID)?.body)?;
        let value = pair.value()?;
        // UTF8String・PrintableString・IA5String。
        if !matches!(value.tag, 0x0c | 0x13 | 0x16) {
            return None;
        }
        let value = std::str::from_utf8(value.body).ok()?.to_owned();
        found.push(Entry { oid, value });
    }
    Some(found)
}

/// X.500 の形の見出し。
fn key(oid: &str) -> Option<&'static str> {
    match oid {
        "2.5.4.6" => Some("C"),
        "2.5.4.8" => Some("S"),
        "2.5.4.7" => Some("L"),
        "2.5.4.10" => Some("O"),
        "2.5.4.11" => Some("OU"),
        "2.5.4.3" => Some("CN"),
        "1.2.840.113549.1.9.1" => Some("E"),
        "2.5.4.9" => Some("STREET"),
        "2.5.4.5" => Some("SERIALNUMBER"),
        "2.5.4.12" => Some("T"),
        "2.5.4.4" => Some("SN"),
        "2.5.4.42" => Some("G"),
        "0.9.2342.19200300.100.1.25" => Some("DC"),
        "2.5.4.17" => Some("PostalCode"),
        "2.5.4.43" => Some("I"),
        "2.5.4.13" => Some("Description"),
        "2.5.4.46" => Some("dnQualifier"),
        _ => None,
    }
}

/// 値を CertNameToStrW の書き方にする。前後の空白か区切りに使う字のある値と空の値は引用符で囲み、引用符は二つ重ねる。
fn quoted(value: &str) -> String {
    let edge = value.starts_with(' ') || value.ends_with(' ');
    if value.is_empty() || edge || value.contains([',', '+', '=', '\n', '"', '<', '>', '#', ';']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// CertNameToStrW の種類 `kind` の文字列。測っていない種類は `None`。
#[must_use]
pub fn text(name: &[u8], kind: u32) -> Option<Written> {
    let mut list = entries(name)?;
    if kind & REVERSE != 0 {
        list.reverse();
    }
    let separator = match kind & (SEMICOLON | CRLF) {
        0 => ", ",
        SEMICOLON => "; ",
        CRLF => "\r\n",
        _ => return None,
    };
    let mut pieces = Vec::new();
    for (at, entry) in list.iter().enumerate() {
        let value = quoted(&entry.value);
        if at > 0 {
            pieces.push(Piece::Text(separator.to_owned()));
        }
        let heading = match kind & !(SEMICOLON | CRLF | REVERSE) {
            SIMPLE => None,
            OIDS => Some(Piece::Numbered(entry.oid.clone())),
            X500 => Some(match key(&entry.oid) {
                Some(known) => Piece::Text(known.to_owned()),
                None => Piece::Text(format!("OID.{}", entry.oid)),
            }),
            _ => return None,
        };
        if let Some(heading) = heading {
            pieces.push(heading);
            pieces.push(Piece::Text("=".to_owned()));
        }
        pieces.push(Piece::Text(value));
    }
    Some(Written(pieces))
}

/// CertGetNameStringW に求める名前。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Display<'a> {
    /// CERT_NAME_EMAIL_TYPE。
    Email,
    /// CERT_NAME_RDN_TYPE と、文字列の種類。
    Whole(u32),
    /// CERT_NAME_ATTR_TYPE と、属性の OID。
    Attribute(&'a str),
    /// CERT_NAME_SIMPLE_DISPLAY_TYPE と CERT_NAME_FRIENDLY_DISPLAY_TYPE。
    Simple,
}

/// 名前 `name` の `display` の文字列。無い属性は空。測っていない選び方は `None`。
#[must_use]
pub fn display(name: &[u8], display: &Display<'_>) -> Option<Written> {
    /// emailAddress。
    const EMAIL: &str = "1.2.840.113549.1.9.1";
    /// commonName。
    const COMMON: &str = "2.5.4.3";
    let list = entries(name)?;
    let value = |oid: &str| list.iter().find(|entry| entry.oid == oid).map(|entry| entry.value.clone());
    match display {
        Display::Email => match value(EMAIL) {
            Some(_) => None,
            None => Some(Written::plain(String::new())),
        },
        Display::Whole(kind) => text(name, *kind),
        Display::Attribute(oid) => Some(Written::plain(value(oid).absent_default(Absent::NotFound))),
        // 共通名の無い名前の代わりの属性は測っていない。
        Display::Simple => value(COMMON).map(Written::plain),
    }
}

