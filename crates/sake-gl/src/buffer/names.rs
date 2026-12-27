//! 名前の付いたバッファの全て。

use super::*;

/// 名前の付いたバッファの全て。名前は作っただけ (`None`) では、まだバッファでない。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Buffers {
    /// 名前ごとのバッファ。
    #[save(1)]
    pub(super) names: BTreeMap<u32, Option<Buffer>>,
}

/// 一度に作る名前の上限。
pub(super) const MOST_NAMES: i32 = 1 << 16;

impl Buffers {
    /// 使っていない名前を `count` 個作る (glGenBuffers)。
    ///
    /// # 契約
    /// - 拒む: 負の数は [`GlError::InvalidValue`]、多すぎる数は [`GlError::OutOfMemory`]
    /// - 後: 0 でない、使っていない、互いに違う名前 @test(sake-gl buffer::tests::made_names_are_new)
    pub fn make(&mut self, count: i32) -> Result<Vec<u32>, GlError> {
        if count < 0 {
            return Err(GlError::InvalidValue);
        }
        if count > MOST_NAMES {
            return Err(GlError::OutOfMemory);
        }
        let mut made = Vec::new();
        let mut name = 1u32;
        while made.len() < crate::number::index(count.cast_unsigned()) {
            if !self.names.contains_key(&name) {
                self.names.insert(name, None);
                made.push(name);
            }
            name = name.checked_add(1).ok_or(GlError::OutOfMemory)?;
        }
        Ok(made)
    }

    /// 名前 `name` を束ねる (glBindBuffer)。初めて束ねた名前は、空のバッファになる。
    ///
    /// # 契約
    /// - 後: 0 でない名前はバッファ。前のバッファはそのまま @test(sake-gl buffer::tests::made_names_are_new)
    pub fn create(&mut self, name: u32) {
        if name != 0 {
            self.names.entry(name).or_default().get_or_insert_default();
        }
    }

    /// 名前がバッファか (glIsBuffer)。
    ///
    /// # 契約
    /// - 後: 束ねたことのある、消していない名前だけ真 @test(sake-gl buffer::tests::made_names_are_new)
    #[must_use]
    pub fn holds(&self, name: u32) -> bool {
        self.names.get(&name).is_some_and(Option::is_some)
    }

    /// 名前 `name` のバッファ。
    ///
    /// # 契約
    /// - 拒む: バッファでなければ (0 を含む) [`GlError::InvalidOperation`]
    /// - 後: そのバッファ @test(sake-gl buffer::tests::made_names_are_new)
    pub fn named(&mut self, name: u32) -> Result<&mut Buffer, GlError> {
        self.names.get_mut(&name).and_then(Option::as_mut).ok_or(GlError::InvalidOperation)
    }

    /// 名前を消す (glDeleteBuffers)。写していれば、写しの番地を返す。
    ///
    /// # 契約
    /// - 後: その名前はバッファでなく、また作れる @test(sake-gl buffer::tests::deleting_unbinds)
    pub fn delete(&mut self, name: u32) -> Option<u32> {
        self.names.remove(&name).flatten().and_then(|buffer| buffer.mapped)
    }

    /// `from` のバッファの中身を `out` に読む。
    ///
    /// # 契約
    /// - 拒む: バッファでないか、写しているか、中身からはみ出せば `false` で、何も書かない
    /// - 後: 中身を読んで `true` @test(sake-gl buffer::tests::reading_stays_inside)
    #[must_use]
    pub fn read(&self, Source { buffer, at }: Source, out: &mut [u8]) -> bool {
        let part = self.names.get(&buffer).and_then(Option::as_ref).filter(|buffer| buffer.mapped.is_none()).and_then(|buffer| buffer.data.get(crate::number::index(at)..)?.get(..out.len()));
        match part {
            Some(part) => {
                out.copy_from_slice(part);
                true
            }
            None => false,
        }
    }

    /// `from` のバッファの中身の並び (glDrawElements の番号)。
    ///
    /// # 契約
    /// - 拒む: バッファでないか、写しているか、中身からはみ出せば `None`
    /// - 後: 並びのバイト @test(sake-gl buffer::tests::reading_stays_inside)
    #[must_use]
    pub fn list(&self, Source { buffer, at }: Source, Listing { count, size }: Listing) -> Option<Vec<u8>> {
        let len = crate::number::index(count.checked_mul(size)?);
        let held = self.names.get(&buffer)?.as_ref().filter(|held| held.mapped.is_none())?;
        held.data.get(crate::number::index(at)..)?.get(..len).map(<[u8]>::to_vec)
    }
}
