//! 番地を含む Windows の構造体を作る。値は構造体の後ろに継ぎ足し、どれも 8 バイトの境に置く。

use sake_kernel32_core::word::Word;

use crate::signed::{Algorithm, Attribute};

#[cfg(test)]
mod tests;

/// 後ろに続ける値の境。
const ALIGNMENT: usize = 8;

/// 構造体の欄。大きさと境は番地の幅で決まる。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    /// DWORD。
    Word(u32),
    /// 番地かハンドル。番地の幅。
    Pointer(u32),
    /// 中に置く構造体。
    Record(Vec<Field>),
}

impl Field {
    /// 境 (中の欄の境の大きいもの)。
    #[must_use]
    pub fn alignment(&self, word: Word) -> usize {
        match self {
            Self::Word(_) => 4,
            Self::Pointer(_) => wide_len(word),
            Self::Record(fields) => fields.iter().map(|field| field.alignment(word)).fold(1, usize::max),
        }
    }

    /// `bytes` の後ろに、境を揃えて欄を足す。構造体は末尾も境に揃える。
    fn put(&self, word: Word, bytes: &mut Vec<u8>) {
        pad_to(bytes, self.alignment(word));
        match self {
            Self::Word(value) => bytes.extend(value.to_le_bytes()),
            Self::Pointer(value) => {
                bytes.extend(u64::from(*value).to_le_bytes().iter().take(wide_len(word)));
            }
            Self::Record(fields) => {
                for field in fields {
                    field.put(word, bytes);
                }
                pad_to(bytes, self.alignment(word));
            }
        }
    }
}

const fn wide_len(word: Word) -> usize {
    match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    }
}

fn pad_to(bytes: &mut Vec<u8>, alignment: usize) {
    if let Some(aligned) = bytes.len().checked_next_multiple_of(alignment) {
        bytes.resize(aligned, 0);
    }
}

/// `items` を構造体の列として並べたバイト。
#[must_use]
pub fn array(word: Word, items: &[Field]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for item in items {
        item.put(word, &mut bytes);
    }
    bytes
}

/// DER の NULL の引数を持つか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Null {
    /// 持たない (署名者の情報)。
    Dropped,
    /// そのまま持つ (証明書)。
    Kept,
}

/// 値の後ろに値を継ぎ足して構造体を作る。番地は `base` から数える。
pub(crate) struct Layout {
    word: Word,
    base: u32,
    bytes: Vec<u8>,
}

impl Layout {
    /// 初めの `header` バイトを後で書く並び。
    pub(crate) fn new(word: Word, base: u32, header: usize) -> Self {
        Self { word, base, bytes: vec![0; header] }
    }

    /// 末尾を境に揃えて、初めを `header` にする。
    pub(crate) fn finish(mut self, header: &[u8]) -> Option<Vec<u8>> {
        self.pad()?;
        self.bytes.get_mut(..header.len())?.copy_from_slice(header);
        Some(self.bytes)
    }

    /// 値を 8 バイトの境に置き、その番地を返す。空の値は置かずに 0。
    pub(crate) fn place(&mut self, value: &[u8]) -> Option<u32> {
        if value.is_empty() {
            return Some(0);
        }
        self.pad()?;
        let at = self.base.wrapping_add(u32::try_from(self.bytes.len()).ok()?);
        self.bytes.extend_from_slice(value);
        Some(at)
    }

    pub(crate) fn pad(&mut self) -> Option<()> {
        let aligned = self.bytes.len().checked_next_multiple_of(ALIGNMENT)?;
        self.bytes.resize(aligned, 0);
        Some(())
    }

    /// CRYPT_DATA_BLOB (大きさと番地)。
    pub(crate) fn blob(&mut self, value: &[u8]) -> Option<Field> {
        let at = self.place(value)?;
        Some(Field::Record(vec![Field::Word(u32::try_from(value.len()).ok()?), Field::Pointer(at)]))
    }

    pub(crate) fn oid(&mut self, oid: &str) -> Option<u32> {
        let mut text = oid.as_bytes().to_vec();
        text.push(0);
        self.place(&text)
    }

    /// CRYPT_ALGORITHM_IDENTIFIER。
    pub(crate) fn algorithm(&mut self, algorithm: &Algorithm<'_>, null: Null) -> Option<Field> {
        let oid = self.oid(&algorithm.oid)?;
        let dropped = null == Null::Dropped && algorithm.parameters == [5, 0];
        let parameters = if dropped { &[][..] } else { algorithm.parameters };
        Some(Field::Record(vec![Field::Pointer(oid), self.blob(parameters)?]))
    }

    /// CRYPT_ATTRIBUTES (数と、CRYPT_ATTRIBUTE の列)。
    pub(crate) fn attributes(&mut self, attributes: &[Attribute<'_>]) -> Option<Field> {
        let mut items = Vec::new();
        for attribute in attributes {
            let oid = self.oid(&attribute.oid)?;
            let mut blobs = Vec::new();
            for value in &attribute.values {
                blobs.push(self.blob(value)?);
            }
            let at = self.place(&array(self.word, &blobs))?;
            items.push(Field::Record(vec![Field::Pointer(oid), Field::Word(u32::try_from(blobs.len()).ok()?), Field::Pointer(at)]));
        }
        let at = self.place(&array(self.word, &items))?;
        Some(Field::Record(vec![Field::Word(u32::try_from(attributes.len()).ok()?), Field::Pointer(at)]))
    }
}

