//! テクスチャの単位ごとの束ね。

use sake_num::{Absent, OrAbsent};

use super::{Bound, Held, Pair, Textures};

impl Textures {
    /// 今の単位を `unit` 番にする。束ねを仕舞って、その単位のものを出す。
    ///
    /// # 契約
    /// - 後: 元の単位に戻せば元の束ね @test(sake-gl texture::tests::units_keep_their_own_names)
    pub fn switch_unit(&mut self, unit: u32) {
        let from = crate::number::index(self.active);
        if unit == self.active {
            return;
        }
        if self.parked.len() <= from {
            self.parked.resize(from.saturating_add(1), Bound::START);
        }
        let held = self.bound();
        if let Some(slot) = self.parked.get_mut(from) {
            *slot = held;
        }
        let Bound { held, keys } = self.bound_at(unit);
        self.held = held;
        self.keys = keys;
        self.active = unit;
    }

    /// 今の単位の束ね。
    ///
    /// # 契約
    /// - 後: 今の名前と値と番号 @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub const fn bound(&self) -> Bound {
        Bound { held: self.held, keys: self.keys }
    }

    /// 単位 `unit` の束ね。
    ///
    /// # 契約
    /// - 後: 今の単位なら今の束ね、他は仕舞ってある束ね @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub fn bound_at(&self, unit: u32) -> Bound {
        if unit == self.active {
            self.bound()
        } else {
            self.parked.get(crate::number::index(unit)).copied().absent(Absent::NotFound, Bound::START)
        }
    }

    /// 束ねを持ったことのある単位の数。
    ///
    /// # 契約
    /// - 後: この数より先の単位は初めの束ね @test(sake-gl texture::tests::units_keep_their_own_names)
    #[must_use]
    pub fn used_units(&self) -> usize {
        self.parked.len().max(crate::number::index(self.active).saturating_add(1))
    }

    /// 単位の番号の順の、名前と値 (glPushAttrib と wglCopyContext が写す)。
    ///
    /// # 契約
    /// - 後: [`Textures::used_units`] 個 @test(sake-gl texture::tests::popped_attributes_bind_again)
    #[must_use]
    pub fn all_held(&self) -> Vec<Pair<Held>> {
        (0u32..).take(self.used_units()).map(|unit| self.bound_at(unit).held).collect()
    }
}

#[cfg(test)]
mod random;
