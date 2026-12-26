//! 番地を含む Windows の構造体を作る。値は構造体の後ろに継ぎ足し、どれも 8 バイトの境に置く。

use crate::signed::{Algorithm, Attribute};

#[cfg(test)]
mod tests;

/// 後ろに続ける値の境。
const ALIGNMENT: usize = 8;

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
    base: u32,
    bytes: Vec<u8>,
}

impl Layout {
    /// 初めの `header` バイトを後で書く並び。
    pub(crate) fn new(base: u32, header: usize) -> Self {
        Self { base, bytes: vec![0; header] }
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
    pub(crate) fn blob(&mut self, value: &[u8]) -> Option<[u32; 2]> {
        let at = self.place(value)?;
        Some([u32::try_from(value.len()).ok()?, at])
    }

    pub(crate) fn oid(&mut self, oid: &str) -> Option<u32> {
        let mut text = oid.as_bytes().to_vec();
        text.push(0);
        self.place(&text)
    }

    /// CRYPT_ALGORITHM_IDENTIFIER。
    pub(crate) fn algorithm(&mut self, algorithm: &Algorithm<'_>, null: Null) -> Option<[u32; 3]> {
        let oid = self.oid(&algorithm.oid)?;
        let dropped = null == Null::Dropped && algorithm.parameters == [5, 0];
        let parameters = if dropped { &[][..] } else { algorithm.parameters };
        let [size, at] = self.blob(parameters)?;
        Some([oid, size, at])
    }

    /// CRYPT_ATTRIBUTES (数と、CRYPT_ATTRIBUTE の列)。
    pub(crate) fn attributes(&mut self, attributes: &[Attribute<'_>]) -> Option<[u32; 2]> {
        let mut items = Vec::new();
        for attribute in attributes {
            let oid = self.oid(&attribute.oid)?;
            let mut blobs = Vec::new();
            for value in &attribute.values {
                blobs.push(self.blob(value)?);
            }
            let at = self.place(&words(blobs.iter().flatten()))?;
            items.push([oid, u32::try_from(blobs.len()).ok()?, at]);
        }
        let at = self.place(&words(items.iter().flatten()))?;
        Some([u32::try_from(attributes.len()).ok()?, at])
    }
}

pub(crate) fn words<'a>(values: impl Iterator<Item = &'a u32>) -> Vec<u8> {
    values.flat_map(|value| value.to_le_bytes()).collect()
}

