//! DER (ITU-T X.690) の値を一つずつ読む。長さは確定形だけで、タグは一バイトのものだけを読む。

/// 値一つ。`all` はタグと長さを含み、`body` は中身だけ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value<'a> {
    /// タグ。
    pub tag: u8,
    /// タグと長さを含む全体。
    pub all: &'a [u8],
    /// 中身。
    pub body: &'a [u8],
}

/// 並んだ値を前から読む。
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// `bytes` を初めから読む。
    #[must_use]
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    /// 残りが無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }

    /// 次の値のタグ。
    #[must_use]
    pub const fn peek(&self) -> Option<u8> {
        match self.rest {
            [first, ..] => Some(*first),
            [] => None,
        }
    }

    /// 次の値。壊れているときと尽きたときは `None`。
    pub fn value(&mut self) -> Option<Value<'a>> {
        let (&tag, after_tag) = self.rest.split_first()?;
        if tag & 0x1f == 0x1f {
            return None;
        }
        let (&first, after_first) = after_tag.split_first()?;
        let (length, after_length) = if first < 0x80 {
            (usize::from(first), after_first)
        } else {
            let count = usize::from(first & 0x7f);
            if count == 0 || count > 4 {
                return None;
            }
            let (digits, after) = after_first.split_at_checked(count)?;
            let length = digits.iter().try_fold(0_usize, |sum, &digit| sum.checked_mul(256)?.checked_add(usize::from(digit)))?;
            (length, after)
        };
        let (body, rest) = after_length.split_at_checked(length)?;
        let used = self.rest.len().checked_sub(rest.len())?;
        let all = self.rest.get(..used)?;
        self.rest = rest;
        Some(Value { tag, all, body })
    }

    /// 次の値がタグ `tag` のときだけ読む。
    pub fn expect(&mut self, tag: u8) -> Option<Value<'a>> {
        if self.peek() == Some(tag) { self.value() } else { None }
    }
}

/// BOOLEAN。
pub const BOOLEAN: u8 = 0x01;
/// BIT STRING。
pub const BIT_STRING: u8 = 0x03;
/// 文脈の [3] (組み立て)。
pub const CONTEXT_3: u8 = 0xa3;
/// SEQUENCE。
pub const SEQUENCE: u8 = 0x30;
/// SET。
pub const SET: u8 = 0x31;
/// INTEGER。
pub const INTEGER: u8 = 0x02;
/// OBJECT IDENTIFIER。
pub const OID: u8 = 0x06;
/// OCTET STRING。
pub const OCTET_STRING: u8 = 0x04;
/// 文脈の [0] (組み立て)。
pub const CONTEXT_0: u8 = 0xa0;
/// 文脈の [1] (組み立て)。
pub const CONTEXT_1: u8 = 0xa1;

/// OBJECT IDENTIFIER の中身を点で区切った十進の文字列にする。壊れていれば `None`。
#[must_use]
pub fn oid_text(body: &[u8]) -> Option<String> {
    let mut arcs = Vec::new();
    let mut arc = 0_u64;
    let mut open = false;
    for &byte in body {
        arc = arc.checked_mul(128)?.checked_add(u64::from(byte & 0x7f))?;
        open = byte & 0x80 != 0;
        if !open {
            arcs.push(arc);
            arc = 0;
        }
    }
    let (&head, rest) = arcs.split_first()?;
    if open {
        return None;
    }
    let first = (head / 40).min(2);
    let second = head.checked_sub(first.checked_mul(40)?)?;
    let mut text = format!("{first}.{second}");
    for arc in rest {
        text.push('.');
        text.push_str(&arc.to_string());
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::{Reader, oid_text};
    use proptest::prelude::*;

    /// 中身 `body` をタグ `tag` の DER にする。
    fn encode(tag: u8, body: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        let size = body.len();
        if size < 0x80 {
            out.push(u8::try_from(size).unwrap());
        } else {
            let digits: Vec<u8> = size.to_be_bytes().into_iter().skip_while(|&b| b == 0).collect();
            out.push(0x80 | u8::try_from(digits.len()).unwrap());
            out.extend(digits);
        }
        out.extend(body);
        out
    }

    proptest! {
        #[test]
        fn value_reads_back_what_was_written(tag in (0_u8..=255).prop_filter("one byte", |t| t & 0x1f != 0x1f),
                                             body in proptest::collection::vec(any::<u8>(), 0..600),
                                             tail in proptest::collection::vec(any::<u8>(), 0..8)) {
            let mut bytes = encode(tag, &body);
            let whole = bytes.len();
            bytes.extend(&tail);
            let mut reader = Reader::new(&bytes);
            prop_assert_eq!(reader.peek(), Some(tag));
            let found = reader.value().unwrap();
            prop_assert_eq!((found.tag, found.body, found.all.len()), (tag, body.as_slice(), whole));
            prop_assert_eq!(reader.is_empty(), tail.is_empty());
        }

        #[test]
        fn a_cut_value_is_refused(body in proptest::collection::vec(any::<u8>(), 1..300), cut in any::<prop::sample::Index>()) {
            let bytes = encode(super::SEQUENCE, &body);
            let kept = &bytes[..cut.index(bytes.len())];
            prop_assert!(Reader::new(kept).expect(super::SEQUENCE).is_none());
        }

        #[test]
        fn oid_text_of_any_bytes_never_panics(body in proptest::collection::vec(any::<u8>(), 0..32)) {
            let text = oid_text(&body);
            prop_assert!(text.is_none_or(|t| t.contains('.')));
        }
    }

    #[test]
    fn oid_of_sha256() {
        assert_eq!(oid_text(&[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01]).as_deref(), Some("2.16.840.1.101.3.4.2.1"));
    }
}
