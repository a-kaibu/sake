//! 返す CREDENTIAL を、呼んだ側の番地の幅で一つのブロックに並べる。CredFree はブロックを丸ごと返す。
//!
//! 並びは、番地の表 (列挙のとき)、CREDENTIAL の並び、属性の並び、文字列とバイトの並び (4 バイトの境に置く)。

#[cfg(test)]
mod tests;

/// 番地の幅で決まる大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    /// 番地。
    pub pointer: usize,
    /// CREDENTIAL。
    pub credential: usize,
    /// CREDENTIAL_ATTRIBUTE。
    pub attribute: usize,
}

impl Sizes {
    /// 番地が 8 バイト (`wide`) か 4 バイトのときの大きさ。
    ///
    /// # 契約
    /// - 後: 32 ビットは 4・52・16、x64 は 8・80・24 @test(every_pointer_leads_to_its_content)
    #[must_use]
    pub const fn of(wide: bool) -> Self {
        if wide { Self { pointer: 8, credential: 80, attribute: 24 } } else { Self { pointer: 4, credential: 52, attribute: 16 } }
    }
}

/// 番地の欄を足す。
fn pointer(into: &mut Vec<u8>, value: u32, wide: bool) {
    into.extend(value.to_le_bytes());
    if wide {
        into.extend([0; 4]);
    }
}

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

/// 番地 `base` のブロックに置くバイトの並び。`table` なら先頭に各資格情報の番地の表を置く。`sizes` は番地の幅ごとの大きさ。
///
/// # 契約
/// - 拒む: 32 ビットの番地に収まらなければ `None`
/// - 後: 全ての番地はブロックの中を指し、指す先は渡した中身 @test(every_pointer_leads_to_its_content)
#[must_use]
pub fn image(base: u32, list: &[Credential], table: bool, sizes: Sizes) -> Option<Vec<u8>> {
    let wide = sizes.pointer == 8;
    let offset = |len: usize| u32::try_from(len).ok().and_then(|len| base.checked_add(len));
    let table_size = if table { list.len().checked_mul(sizes.pointer)? } else { 0 };
    let structures = table_size.checked_add(list.len().checked_mul(sizes.credential)?)?;
    let attributes = list.iter().try_fold(0_usize, |sum, one| sum.checked_add(one.attributes.len()))?;
    let data_start = structures.checked_add(attributes.checked_mul(sizes.attribute)?)?;
    let mut data = Data { base: offset(data_start)?, bytes: Vec::new() };
    let mut head = Vec::with_capacity(data_start);
    if table {
        for index in 0..list.len() {
            let at = offset(table_size.checked_add(index.checked_mul(sizes.credential)?)?)?;
            pointer(&mut head, at, wide);
        }
    }
    let mut rows = Vec::new();
    let mut next_attribute = structures;
    for one in list {
        let attribute_at = if one.attributes.is_empty() { 0 } else { offset(next_attribute)? };
        for attribute in &one.attributes {
            let keyword = data.put(&attribute.keyword)?;
            let value = data.put(&attribute.value)?;
            pointer(&mut rows, keyword, wide);
            rows.extend(attribute.flags.to_le_bytes());
            rows.extend(u32::try_from(attribute.value.len()).ok()?.to_le_bytes());
            pointer(&mut rows, value, wide);
        }
        next_attribute = next_attribute.checked_add(one.attributes.len().checked_mul(sizes.attribute)?)?;
        let target = data.put(&one.target)?;
        let comment = data.optional(one.comment.as_ref())?;
        let written = one.written.to_le_bytes();
        let blob = data.put(&one.blob)?;
        let alias = data.optional(one.alias.as_ref())?;
        let user = data.optional(one.user.as_ref())?;
        head.extend(one.flags.to_le_bytes());
        head.extend(one.kind.to_le_bytes());
        pointer(&mut head, target, wide);
        pointer(&mut head, comment, wide);
        head.extend(written);
        head.extend(u32::try_from(one.blob.len()).ok()?.to_le_bytes());
        // x64 は番地の欄が 8 バイトの境に来る。
        if wide {
            head.extend([0; 4]);
        }
        pointer(&mut head, blob, wide);
        head.extend(one.persist.to_le_bytes());
        head.extend(u32::try_from(one.attributes.len()).ok()?.to_le_bytes());
        for value in [attribute_at, alias, user] {
            pointer(&mut head, value, wide);
        }
    }
    head.extend(rows);
    head.extend(data.bytes);
    offset(head.len())?;
    Some(head)
}
