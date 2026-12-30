//! 汎用の頂点属性の配列 (glVertexAttribPointer と glEnableVertexAttribArray)。

use super::*;
use super::kinds::Reading;
use crate::state::MOST_ATTRIBUTES;

/// 汎用の属性の配列の数。
pub(super) const ATTRIBUTES: usize = crate::number::index(MOST_ATTRIBUTES);

/// 一つの汎用の属性の、ゲストのメモリの並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Attribute {
    /// 並び。
    pub track: Track,
    /// 整数の型の値を -1 から 1 (符号の無い型は 0 から 1) にするか。
    pub normalized: bool,
}

impl Attribute {
    /// 始めの値。
    pub(super) const START: Attribute = Attribute { track: Track { size: 4, kind: Kind::Float, stride: 0, at: 0, enabled: false, buffer: 0 }, normalized: false };

    /// 要素のバイト `bytes` の値。無い成分は (0, 0, 0, 1) のもの。
    fn values(&self, bytes: &[u8]) -> [f32; 4] {
        let reading = if self.normalized { Reading::Unit } else { Reading::Number };
        let mut values = crate::state::FIRST_COORDS;
        for (value, part) in values.iter_mut().zip(bytes.chunks(crate::number::index(self.track.kind.size()))) {
            let mut word = [0; 8];
            for (to, from) in word.iter_mut().zip(part) {
                *to = *from;
            }
            *value = self.track.kind.part(word, reading);
        }
        values
    }
}

/// [`Arrays::point_attribute`] の引数。
#[derive(Clone, Copy, Debug)]
pub struct Pointing {
    /// 属性の番号。
    pub index: u32,
    /// 成分の数・型の語・要素の間のバイトの数。
    pub shape: Shape,
    /// 値を正規化するか。
    pub normalized: bool,
}

impl Arrays {
    /// 番号 `index` の属性の配列。
    fn attribute(&mut self, index: u32) -> Result<&mut Attribute, GlError> {
        self.attributes.get_mut(crate::number::index(index)).ok_or(GlError::InvalidValue)
    }

    /// 番号 `index` の属性の配列の今の姿。番号が [`MOST_ATTRIBUTES`] 以上は [`GlError::InvalidValue`]。
    pub(crate) fn asked(&self, index: u32) -> Result<Attribute, GlError> {
        self.attributes.get(crate::number::index(index)).copied().ok_or(GlError::InvalidValue)
    }

    /// 属性の配列の並びを覚える (glVertexAttribPointer)。
    ///
    /// # 契約
    /// - 拒む: 番号が [`MOST_ATTRIBUTES`] 以上・成分の数が 1 から 4 の外・負の間は [`GlError::InvalidValue`]、知らない型は [`GlError::InvalidEnum`]
    /// - 後: その番号の並びだけが変わり、使うかは同じ @test(sake-gl array::tests::attributes_replace_the_position)
    /// - 失敗: 何も変えない @test(sake-gl array::tests::attributes_replace_the_position)
    pub fn point_attribute(&mut self, Pointing { index, shape: Shape { size, kind, stride }, normalized }: Pointing, at: u32) -> Result<(), GlError> {
        let buffer = self.bound.array;
        let attribute = self.attribute(index)?;
        if !(1..=4).contains(&size) || stride < 0 {
            return Err(GlError::InvalidValue);
        }
        let kind = Kind::new(kind).ok_or(GlError::InvalidEnum)?;
        *attribute = Attribute { track: Track { size, kind, stride, at, enabled: attribute.track.enabled, buffer }, normalized };
        Ok(())
    }

    /// 属性の配列を使うかを変える (glEnableVertexAttribArray)。
    ///
    /// # 契約
    /// - 拒む: 番号が [`MOST_ATTRIBUTES`] 以上は [`GlError::InvalidValue`]
    /// - 後: その番号だけが変わる @test(sake-gl array::tests::attributes_replace_the_position)
    pub fn enable_attribute(&mut self, index: u32, enabled: bool) -> Result<(), GlError> {
        self.attribute(index)?.track.enabled = enabled;
        Ok(())
    }

    /// 番号 `index` の属性の配列を使うなら、要素 `element` を読んで呼び出しにする。
    pub(super) fn attribute_element<E>(&self, index: u32, element: u32, read: &mut impl FnMut(Source, &mut [u8]) -> Result<(), E>) -> Result<Option<Command>, E> {
        let Some(attribute) = self.attributes.get(crate::number::index(index)).filter(|attribute| attribute.track.enabled) else { return Ok(None) };
        let mut bytes = [0; 32];
        let (part, _) = bytes.split_at_mut_checked(crate::number::index(attribute.track.len())).absent_default(Absent::OutOfRange);
        read(Source { buffer: attribute.track.buffer, at: attribute.track.place(element) }, part)?;
        Ok(Some(Command::VertexAttrib(index, attribute.values(part))))
    }
}
