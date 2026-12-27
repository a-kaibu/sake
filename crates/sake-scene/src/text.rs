//! ゲストの持つ文字。

use core::fmt::{self, Write as _};
use core::str::Chars;

/// UTF-16 の単位の並び。ゲストの文字は対になっていないサロゲートを持てるので、`String` にせず単位のまま持つ。
///
/// 文字にする形 (`Display`) は引用符で囲んだ一行で、[`Text::unquote`] で元の単位の並びに戻る。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text(Vec<u16>);

/// ASCII の字 `letter` の単位。
const fn unit(letter: u8) -> u16 {
    u16::from_le_bytes([letter, 0])
}

impl From<&str> for Text {
    fn from(text: &str) -> Text {
        Text(text.encode_utf16().collect())
    }
}

impl Text {
    /// 数の欄の、引用符を付けない形。
    pub(crate) fn bare(&self) -> String {
        self.to_string().trim_matches('"').to_owned()
    }

    /// 単位の並び `units` の文字。
    #[must_use]
    pub fn new(units: &[u16]) -> Text {
        Text(units.to_vec())
    }

    /// UTF-8 のバイトの列。対になっていないサロゲートは、同じ三バイトの形 (WTF-8) にする。
    #[must_use]
    pub fn to_wtf8(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        for point in self.code_points() {
            if let Some(letter) = char::from_u32(point) {
                bytes.extend_from_slice(letter.encode_utf8(&mut [0; 4]).as_bytes());
            } else {
                let [low, high, ..] = point.to_le_bytes();
                bytes.extend_from_slice(&[0xE0 | (high >> 4), 0x80 | ((high & 0x0F) << 2) | (low >> 6), 0x80 | (low & 0x3F)]);
            }
        }
        bytes
    }

    /// 単位が一つも無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// 符号点の並び。対になったサロゲートは一つの符号点にし、対になっていないサロゲートはそのままの値にする。
    fn code_points(&self) -> impl Iterator<Item = u32> {
        let mut rest = &self.0[..];
        core::iter::from_fn(move || {
            let (first, after) = rest.split_first()?;
            rest = after;
            let first = u32::from(*first);
            if let (0xD800..=0xDBFF, Some((second @ 0xDC00..=0xDFFF, after))) = (first, after.split_first()) {
                rest = after;
                return Some(0x1_0000_u32.wrapping_add(((first & 0x3FF) << 10) | (u32::from(*second) & 0x3FF)));
            }
            Some(first)
        })
    }

    /// ボタンや項目の文字から、下線のキーの印 `&` を除く (`&&` は一つの `&`)。
    #[must_use]
    pub fn without_mnemonic(&self) -> Text {
        let mut marked = false;
        let kept = self.0.iter().copied().filter(|letter| {
            marked = *letter == unit(b'&') && !marked;
            !marked
        });
        Text(kept.collect())
    }

    /// 最初のタブの前と、タブがあればその後 (メニューの項目の名前とキー)。
    #[must_use]
    pub fn split_tab(&self) -> (Text, Option<Text>) {
        let before: Vec<_> = self.0.iter().copied().take_while(|letter| *letter != unit(b'\t')).collect();
        let after = self.0.get(before.len().saturating_add(1)..).map(Text::new);
        (Text::new(&before), after)
    }

    /// `Display` の形を読む。引用符で始まって終わり、中の形が正しくなければ `None`。
    #[must_use]
    pub fn unquote(quoted: &str) -> Option<Text> {
        let mut rest = quoted.strip_prefix('"')?.strip_suffix('"')?.chars();
        let mut units = Vec::new();
        while let Some(letter) = rest.next() {
            let letter = match letter {
                '"' => return None,
                '\\' => match rest.next()? {
                    '"' => '"',
                    '\\' => '\\',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'u' => {
                        let code = code_point(&mut rest)?;
                        // サロゲートは `char` でないので、単位のまま置く。
                        match u16::try_from(code) {
                            Ok(unit) => units.push(unit),
                            Err(_) => units.extend_from_slice(char::from_u32(code)?.encode_utf16(&mut [0; 2])),
                        }
                        continue;
                    }
                    _ => return None,
                },
                letter => letter,
            };
            units.extend_from_slice(letter.encode_utf16(&mut [0; 2]));
        }
        Some(Text(units))
    }
}

/// `{16 進}` の符号点。
fn code_point(rest: &mut Chars<'_>) -> Option<u32> {
    let (digits, after) = rest.as_str().strip_prefix('{')?.split_once('}')?;
    let code = u32::from_str_radix(digits, 16).ok()?;
    *rest = after.chars();
    Some(code)
}

impl fmt::Display for Text {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_char('"')?;
        for code in self.code_points() {
            match char::from_u32(code) {
                Some('"') => out.write_str("\\\"")?,
                Some('\\') => out.write_str("\\\\")?,
                Some('\n') => out.write_str("\\n")?,
                Some('\r') => out.write_str("\\r")?,
                Some('\t') => out.write_str("\\t")?,
                Some(letter) if !letter.is_control() => out.write_char(letter)?,
                Some(_) | None => write!(out, "\\u{{{code:x}}}")?,
            }
        }
        out.write_char('"')
    }
}
