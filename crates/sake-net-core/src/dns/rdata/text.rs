//! 文字列の欄の直し方。

use super::*;

impl Reader<'_> {
    /// 版の並びの文字列。W で UTF-8 でなければ `None`。
    pub(super) fn encoded(&self, text: &[u8]) -> Option<Vec<u8>> {
        match self.charset {
            Charset::Utf8 => Some(text.iter().copied().chain([0]).collect()),
            Charset::Wide => str::from_utf8(text).ok().map(|text| wide_bytes(text.encode_utf16())),
        }
    }

    /// データの中の名前やそれと同じ扱いの文字列。
    pub(super) fn strict(&mut self, text: &[u8]) -> Result<Item, u32> {
        if self.charset == Charset::Wide && text.is_empty() {
            self.last_error = Some(LastError::EmptyText);
        }
        if let Some(bytes) = self.encoded(text) {
            Ok(pointer(bytes))
        } else {
            self.last_error = Some(LastError::NoTranslation);
            Err(INVALID_DATA)
        }
    }

    /// TXT などの文字列。W で UTF-8 でなければ ANSI の表で直す。
    pub(super) fn loose(&mut self, text: &[u8]) -> Item {
        let text = text.split(|&byte| byte == 0).next().absent(Absent::Empty, text);
        let bytes = match self.charset {
            Charset::Utf8 => text.iter().copied().chain([0]).collect(),
            Charset::Wide => {
                if text.is_empty() {
                    self.last_error = Some(LastError::EmptyText);
                }
                match str::from_utf8(text) {
                    Ok(text) => wide_bytes(text.encode_utf16()),
                    Err(_invalid) => {
                        self.last_error = Some(LastError::NoTranslation);
                        if let Some(units) = codepage::wide(text, self.ansi) {
                            wide_bytes(units.into_iter())
                        } else {
                            self.unconvertible = true;
                            vec![0, 0]
                        }
                    }
                }
            }
        };
        Item::Pointer { bytes, counted: false }
    }

    /// TXT・HINFO・ISDN・X25 の欄。長さがデータを越える文字列は空の文字列一つにして終える。
    pub(super) fn strings(&mut self, mut data: &[u8]) -> Result<Vec<Item>, u32> {
        let mut texts = Vec::new();
        while let Some((&length, rest)) = data.split_first() {
            if let Some((text, after)) = rest.split_at_checked(usize::from(length)) {
                texts.push(self.loose(text));
                data = after;
            } else {
                let empty = match self.charset {
                    Charset::Wide => vec![0, 0],
                    Charset::Utf8 => vec![0],
                };
                texts.push(Item::Pointer { bytes: empty, counted: false });
                break;
            }
        }
        let count = u32::try_from(texts.len()).map_err(|_| INVALID_DATA)?;
        let mut items = vec![Item::Bytes(count.to_le_bytes().to_vec())];
        items.append(&mut texts);
        Ok(items)
    }
}
