//! 返す CREDENTIAL (32 ビット) を一つのブロックに並べる。CredFree はブロックを丸ごと返す。
//!
//! 並びは、番地の表 (列挙のとき)、CREDENTIAL の並び、属性の並び、文字列とバイトの並び (4 バイトの境に置く)。

#[cfg(test)]
mod tests;

/// CREDENTIAL の大きさ。
pub const CREDENTIAL_SIZE: usize = 52;
/// CREDENTIAL_ATTRIBUTE の大きさ。
pub const ATTRIBUTE_SIZE: usize = 16;

/// 並べる属性。文字列は終わりの 0 を含むバイトの並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    /// キーワード。
    pub keyword: Vec<u8>,
    /// Flags。
    pub flags: u32,
    /// 値。
    pub value: Vec<u8>,
}

/// 並べる資格情報。文字列は終わりの 0 を含むバイトの並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credential {
    /// Flags。
    pub flags: u32,
    /// Type。
    pub kind: u32,
    /// TargetName。
    pub target: Vec<u8>,
    /// Comment。
    pub comment: Option<Vec<u8>>,
    /// LastWritten。
    pub written: u64,
    /// CredentialBlob。
    pub blob: Vec<u8>,
    /// Persist。
    pub persist: u32,
    /// Attributes。
    pub attributes: Vec<Attribute>,
    /// TargetAlias。
    pub alias: Option<Vec<u8>>,
    /// UserName。
    pub user: Option<Vec<u8>>,
}

/// 文字列とバイトの並びを置く所。
struct Data {
    /// 置き始めの番地。
    base: u32,
    /// 置いた中身。
    bytes: Vec<u8>,
}

impl Data {
    /// `value` を置いて番地を返す。空の並びは置かず 0。
    fn put(&mut self, value: &[u8]) -> Option<u32> {
        if value.is_empty() {
            return Some(0);
        }
        let at = self.base.checked_add(u32::try_from(self.bytes.len()).ok()?)?;
        self.bytes.extend_from_slice(value);
        self.bytes.resize(self.bytes.len().checked_next_multiple_of(4)?, 0);
        Some(at)
    }

    /// 有れば置いて番地を返す。無ければ 0。
    fn optional(&mut self, value: Option<&Vec<u8>>) -> Option<u32> {
        match value {
            Some(value) => self.put(value),
            None => Some(0),
        }
    }
}

/// 番地 `base` のブロックに置くバイトの並び。`table` なら先頭に各資格情報の番地の表を置く。
///
/// # 契約
/// - 拒む: 32 ビットの番地に収まらなければ `None`
/// - 後: 全ての番地はブロックの中を指し、指す先は渡した中身 @test(every_pointer_leads_to_its_content)
#[must_use]
pub fn image(base: u32, list: &[Credential], table: bool) -> Option<Vec<u8>> {
    let offset = |len: usize| u32::try_from(len).ok().and_then(|len| base.checked_add(len));
    let table_size = if table { list.len().checked_mul(4)? } else { 0 };
    let structures = table_size.checked_add(list.len().checked_mul(CREDENTIAL_SIZE)?)?;
    let attributes = list.iter().try_fold(0_usize, |sum, one| sum.checked_add(one.attributes.len()))?;
    let data_start = structures.checked_add(attributes.checked_mul(ATTRIBUTE_SIZE)?)?;
    let mut data = Data { base: offset(data_start)?, bytes: Vec::new() };
    let mut head = Vec::with_capacity(data_start);
    if table {
        for index in 0..list.len() {
            let at = offset(table_size.checked_add(index.checked_mul(CREDENTIAL_SIZE)?)?)?;
            head.extend(at.to_le_bytes());
        }
    }
    let mut rows = Vec::new();
    let mut next_attribute = structures;
    for one in list {
        let attribute_at = if one.attributes.is_empty() { 0 } else { offset(next_attribute)? };
        for attribute in &one.attributes {
            let keyword = data.put(&attribute.keyword)?;
            let value = data.put(&attribute.value)?;
            for field in [keyword, attribute.flags, u32::try_from(attribute.value.len()).ok()?, value] {
                rows.extend(field.to_le_bytes());
            }
        }
        next_attribute = next_attribute.checked_add(one.attributes.len().checked_mul(ATTRIBUTE_SIZE)?)?;
        let target = data.put(&one.target)?;
        let comment = data.optional(one.comment.as_ref())?;
        let written = one.written.to_le_bytes();
        let blob = data.put(&one.blob)?;
        let alias = data.optional(one.alias.as_ref())?;
        let user = data.optional(one.user.as_ref())?;
        for field in [one.flags, one.kind, target, comment] {
            head.extend(field.to_le_bytes());
        }
        head.extend(written);
        for field in [
            u32::try_from(one.blob.len()).ok()?,
            blob,
            one.persist,
            u32::try_from(one.attributes.len()).ok()?,
            attribute_at,
            alias,
            user,
        ] {
            head.extend(field.to_le_bytes());
        }
    }
    head.extend(rows);
    head.extend(data.bytes);
    offset(head.len())?;
    Some(head)
}
