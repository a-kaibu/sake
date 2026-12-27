//! バッファを結ぶ先と、結んであるもの。

use super::*;

/// 束ねる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// GL_ARRAY_BUFFER。
    Array,
    /// GL_ELEMENT_ARRAY_BUFFER。
    Element,
}

impl Target {
    /// 語 `word` の所。
    ///
    /// # 契約
    /// - 拒む: 他の語は [`GlError::InvalidEnum`]
    /// - 後: 語の所 @test(sake-gl buffer::tests::words_name_targets_and_usages)
    pub const fn new(word: u32) -> Result<Target, GlError> {
        match word {
            0x8892 => Ok(Target::Array),
            0x8893 => Ok(Target::Element),
            _ => Err(GlError::InvalidEnum),
        }
    }
}

/// 二つの所に束ねた名前 (0 は無し)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Bindings {
    /// GL_ARRAY_BUFFER の名前。
    #[save(1)]
    pub array: u32,
    /// GL_ELEMENT_ARRAY_BUFFER の名前。
    #[save(2)]
    pub element: u32,
}

impl Bindings {
    /// 所 `target` の名前。
    ///
    /// # 契約
    /// - 後: その所の名前 @test(sake-gl buffer::tests::deleting_unbinds)
    #[must_use]
    pub const fn get(&self, target: Target) -> u32 {
        match target {
            Target::Array => self.array,
            Target::Element => self.element,
        }
    }

    /// 所 `target` に `name` を束ねる。
    ///
    /// # 契約
    /// - 後: その所だけが変わる @test(sake-gl buffer::tests::deleting_unbinds)
    pub const fn bind(&mut self, target: Target, name: u32) {
        match target {
            Target::Array => self.array = name,
            Target::Element => self.element = name,
        }
    }

    /// 消した名前 `name` を束ねた所を無しに戻す。
    ///
    /// # 契約
    /// - 後: `name` を束ねた所は 0、他はそのまま @test(sake-gl buffer::tests::deleting_unbinds)
    pub const fn forget(&mut self, name: u32) {
        if self.array == name {
            self.array = 0;
        }
        if self.element == name {
            self.element = 0;
        }
    }
}
