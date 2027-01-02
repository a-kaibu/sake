//! ゲストの番地の配列の引数 (`LPCSTR *` など)。要素の幅は呼んだプログラムの番地の幅。

#[cfg(test)]
mod tests;

use sake_mem::guest::Va;
use sake_save::Save;

use super::{Class, Lost, Portable};
use crate::args::FromArg;
use crate::guest::Guest;
use crate::step::Halt;
use crate::word::Word;

/// ゲストの番地の配列。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct PointersIn {
    at: Va,
    width: Word,
}

impl PointersIn {
    /// 32 ビットの配列。
    #[must_use]
    pub const fn narrow(at: Va) -> Self {
        Self { at, width: Word::Narrow }
    }

    /// 配列が NULL か。
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.at.get() == 0
    }

    /// `index` 番目の要素の番地の在りか。
    ///
    /// # 契約
    /// - 後: 始まりに `index` 個の番地の幅を足した番地 (2^32 で割った余り) @test(prop_elements_are_a_pointer_apart)
    #[must_use]
    pub const fn slot(self, index: u32) -> Va {
        Va::new(self.at.get().wrapping_add(index.wrapping_mul(self.width.size())))
    }

    /// `index` 番目の要素 (番地)。
    ///
    /// # Errors
    /// 読めない配列と、4 GiB 以上の番地。
    pub fn element(self, guest: &mut Guest<'_>, index: u32) -> Result<Va, Halt> {
        crate::invoke::pointer(guest, self.slot(index).get(), self.width).map(Va::new)
    }
}

impl FromArg for PointersIn {
    fn from_arg(word: u32) -> Self {
        Self::narrow(Va::new(word))
    }
}

impl Portable for PointersIn {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(|at| Self { at: Va::new(at), width })
    }
}
