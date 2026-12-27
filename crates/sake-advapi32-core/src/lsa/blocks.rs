//! LSA の関数が返すヒープのブロックの中身。一つのブロックに、構造体の並び、続けて指す先の文字と SID を置く。
//!
//! `LSA_UNICODE_STRING` は長さと入れ物の大きさ (バイト、16 ビット) と文字の番地。番地の欄は呼んだプログラムの幅で、その幅に
//! そろえる。

#[cfg(test)]
mod tests;

/// 番地の欄の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Width {
    /// 32 ビットのプログラム。
    Narrow,
    /// x64 のプログラム。
    Wide,
}

/// 構造体の並びの一つの欄。
#[derive(Clone, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Field {
    /// 32 ビットの値。
    Word(u32),
    /// 0 のバイトを `0` 個。
    Zeros(u32),
    /// NULL の番地。
    Null,
    /// 同じ塊の先頭から数えた位置を指す番地。
    Within(u32),
    /// 番地の幅の値。
    Long(u32),
    /// 文字列の構造体。`None` は長さ 0 で NULL を指す。`Some` は終わりの 0 を含めた文字を置いて指す。
    Text(Option<String>),
    /// 終わりの 0 を置かず、入れ物の大きさが長さと同じ文字列の構造体。
    Counted(String),
    /// SID を置いて指す番地。
    Sid(Vec<u8>),
    /// 欄の並びを置いて指す番地。
    Array(Vec<Field>),
    /// 一つの構造体の終わり (番地の欄の境までそろえる)。
    End,
}

/// 組み立てている途中のブロック。
struct Writer {
    base: u32,
    width: Width,
    bytes: Vec<u8>,
}

impl Writer {
    /// 次の番地の欄の境までそろえる。
    fn align(&mut self) {
        let size = match self.width {
            Width::Narrow => 4,
            Width::Wide => 8,
        };
        while !self.bytes.len().is_multiple_of(size) {
            self.bytes.push(0);
        }
    }

    /// 番地の欄を `value` で足す。
    fn pointer(&mut self, value: u32) {
        self.align();
        self.bytes.extend_from_slice(&value.to_le_bytes());
        if self.width == Width::Wide {
            self.bytes.extend_from_slice(&[0; 4]);
        }
    }

    /// `at` の番地の欄を、今の終わりの番地にする。
    fn point_here(&mut self, at: usize) -> Option<()> {
        let here = self.base.checked_add(u32::try_from(self.bytes.len()).ok()?)?;
        self.bytes.get_mut(at..at.checked_add(4)?)?.copy_from_slice(&here.to_le_bytes());
        Some(())
    }

    /// 欄の並び `fields` を置き、指す先を後ろに続ける。
    fn put(&mut self, fields: &[Field]) -> Option<()> {
        let mut pending: Vec<(usize, &Field)> = Vec::new();
        for field in fields {
            match field {
                Field::Word(value) => self.bytes.extend_from_slice(&value.to_le_bytes()),
                Field::Zeros(count) => self.bytes.resize(self.bytes.len().checked_add(usize::try_from(*count).ok()?)?, 0),
                Field::Null => self.pointer(0),
                Field::Within(offset) => self.pointer(self.base.checked_add(*offset)?),
                Field::End => self.align(),
                Field::Long(value) => self.pointer(*value),
                Field::Text(text) => {
                    self.align();
                    let length = match text {
                        Some(text) => u16::try_from(text.encode_utf16().count().checked_mul(2)?).ok()?,
                        None => 0,
                    };
                    let room = if text.is_some() { length.checked_add(2)? } else { 0 };
                    self.bytes.extend_from_slice(&length.to_le_bytes());
                    self.bytes.extend_from_slice(&room.to_le_bytes());
                    self.align();
                    if text.is_some() {
                        pending.push((self.bytes.len(), field));
                    }
                    self.pointer(0);
                }
                Field::Counted(text) => {
                    self.align();
                    let length = u16::try_from(text.encode_utf16().count().checked_mul(2)?).ok()?;
                    self.bytes.extend_from_slice(&length.to_le_bytes());
                    self.bytes.extend_from_slice(&length.to_le_bytes());
                    self.align();
                    pending.push((self.bytes.len(), field));
                    self.pointer(0);
                }
                Field::Sid(_) | Field::Array(_) => {
                    self.align();
                    pending.push((self.bytes.len(), field));
                    self.pointer(0);
                }
            }
        }
        // 構造体の終わりは番地の欄の境。
        self.align();
        for (at, field) in pending {
            self.align();
            self.point_here(at)?;
            match field {
                Field::Text(Some(text)) => {
                    for unit in text.encode_utf16().chain([0]) {
                        self.bytes.extend_from_slice(&unit.to_le_bytes());
                    }
                }
                Field::Counted(text) => {
                    for unit in text.encode_utf16() {
                        self.bytes.extend_from_slice(&unit.to_le_bytes());
                    }
                }
                Field::Sid(sid) => self.bytes.extend_from_slice(sid),
                Field::Array(fields) => self.put(fields)?,
                Field::Word(_) | Field::Zeros(_) | Field::Null | Field::Within(_) | Field::Long(_) | Field::Text(None) | Field::End => return None,
            }
        }
        Some(())
    }
}

/// 番地 `base` に置くブロックの中身。
///
/// # 契約
/// - 拒む: 番地か文字の長さが欄に入らなければ `None`
/// - 後: 大きさは `base` によらない @test(the_size_does_not_depend_on_the_place)
/// - 後: 文字列の番地はブロックの中の、その文字を指す @test(texts_read_back_through_their_pointers)
#[must_use]
pub fn encode(fields: &[Field], base: u32, width: Width) -> Option<Vec<u8>> {
    let mut writer = Writer { base, width, bytes: Vec::new() };
    writer.put(fields)?;
    Some(writer.bytes)
}
