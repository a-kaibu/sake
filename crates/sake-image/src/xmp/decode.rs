//! XMP の中身の文字コード。Windows は UTF-8、UTF-16、UTF-32 を順に試し、UTF-8 は長すぎる書き方も読む。

/// 文字コード。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Encoding {
    /// UTF-8。
    Utf8,
    /// 下の桁が先の UTF-16。
    Utf16Le,
    /// 下の桁が先の UTF-32。
    Utf32Le,
    /// 上の桁が先の UTF-16。
    Utf16Be,
    /// 上の桁が先の UTF-32。
    Utf32Be,
}

/// 試す順。
pub(super) const ORDER: [Encoding; 5] = [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf32Le, Encoding::Utf16Be, Encoding::Utf32Be];

/// 読めた所まで。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Decoded {
    /// 読めない所の前の文字。
    pub(super) text: String,
    /// 読めない所があるとき、そこが入力の終わりで字が切れたものか。
    pub(super) cut: Option<bool>,
}

/// `bytes` を `encoding` で読む。
///
/// UTF-8 は初めのバイトの上の 1 の数が字のバイト数で、値が小さくても読む。0 になる 2 バイト以上の字、代用の値、
/// 0x10FFFF より上は読めない。初めのバイトから読めないときは、切れたものにしない。
pub(super) fn decode(bytes: &[u8], encoding: Encoding) -> Decoded {
    match encoding {
        Encoding::Utf8 => utf8(bytes),
        Encoding::Utf16Le => utf16(bytes, u16::from_le_bytes),
        Encoding::Utf16Be => utf16(bytes, u16::from_be_bytes),
        Encoding::Utf32Le => utf32(bytes, u32::from_le_bytes),
        Encoding::Utf32Be => utf32(bytes, u32::from_be_bytes),
    }
}

/// UTF-8 の文字。
fn utf8(bytes: &[u8]) -> Decoded {
    let mut text = String::with_capacity(bytes.len());
    let mut at = 0_usize;
    while let Some(&lead) = bytes.get(at) {
        let left = bytes.len().saturating_sub(at);
        let cut = at != 0 && u32::try_from(left).is_ok_and(|left| left < lead.leading_ones());
        let (size, bits) = match lead.leading_ones() {
            0 => (1_usize, 0x7f_u8),
            2 => (2, 0x1f),
            3 => (3, 0x0f),
            4 => (4, 0x07),
            _ => return Decoded { text, cut: Some(cut) },
        };
        let mut value = u32::from(lead & bits);
        for step in 1..size {
            match bytes.get(at.saturating_add(step)) {
                Some(&next) if next.leading_ones() == 1 => value = (value << 6) | u32::from(next & 0x3f),
                Some(_) | None => return Decoded { text, cut: Some(cut) },
            }
        }
        match char::from_u32(value) {
            Some(letter) if value != 0 || size == 1 => text.push(letter),
            Some(_) | None => return Decoded { text, cut: Some(cut) },
        }
        at = at.saturating_add(size);
    }
    Decoded { text, cut: None }
}

/// UTF-16 の文字。
fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Decoded {
    let (pairs, rest) = bytes.as_chunks::<2>();
    let mut text = String::new();
    let mut units = pairs.iter().map(|&pair| unit(pair)).peekable();
    while let Some(first) = units.next() {
        if let Some(letter) = char::from_u32(u32::from(first)) {
            text.push(letter);
            continue;
        }
        // 代用の値。上の半分の後に下の半分が要る。
        let high = (0xd800..0xdc00).contains(&first);
        let Some(&second) = units.peek() else { return Decoded { text, cut: Some(high) } };
        let pair = (u32::from(first & 0x3ff) << 10 | u32::from(second & 0x3ff)).checked_add(0x1_0000);
        match pair.filter(|_| high && (0xdc00..0xe000).contains(&second)).and_then(char::from_u32) {
            Some(letter) => text.push(letter),
            None => return Decoded { text, cut: Some(false) },
        }
        units.next();
    }
    Decoded { text, cut: (!rest.is_empty()).then_some(true) }
}

/// UTF-32 の文字。
fn utf32(bytes: &[u8], unit: fn([u8; 4]) -> u32) -> Decoded {
    let (quads, rest) = bytes.as_chunks::<4>();
    let mut text = String::new();
    for &quad in quads {
        let Some(letter) = char::from_u32(unit(quad)) else { return Decoded { text, cut: Some(false) } };
        text.push(letter);
    }
    Decoded { text, cut: (!rest.is_empty()).then_some(true) }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{decode, Decoded, Encoding, ORDER};

    proptest! {
        #[test]
        fn decode_reads_what_each_encoding_writes(text in ".*") {
            let le16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let be16: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
            let le32: Vec<u8> = text.chars().flat_map(|letter| u32::from(letter).to_le_bytes()).collect();
            let be32: Vec<u8> = text.chars().flat_map(|letter| u32::from(letter).to_be_bytes()).collect();
            let written = [
                (text.as_bytes().to_vec(), Encoding::Utf8),
                (le16, Encoding::Utf16Le),
                (be16, Encoding::Utf16Be),
                (le32, Encoding::Utf32Le),
                (be32, Encoding::Utf32Be),
            ];
            for (bytes, encoding) in written {
                prop_assert_eq!(decode(&bytes, encoding), Decoded { text: text.clone(), cut: None });
            }
        }

        #[test]
        fn any_bytes_are_decoded(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
            for encoding in ORDER {
                let decoded = decode(&bytes, encoding);
                prop_assert!(decoded.text.chars().count() <= bytes.len());
            }
        }
    }
}
