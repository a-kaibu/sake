//! 宣言した標本と、標本の命令が座標に求める成分 (Windows 実機 guest/d3d9ps3coord.golden)。

use sake_save::Save;

/// `dcl_2d`。
const FLAT: u32 = 0x9000_0000;
/// 投影と偏りの命令と texldl が、座標のほかに読む成分 w。
const EXTRA: u32 = 0x8;

/// 宣言した標本の集まり。座標の成分は標本の種類で決まる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Samplers {
    /// 宣言した番号。
    declared: u32,
    /// そのうち座標を三つ持つ (立方体か立体の) 番号。
    deep: u32,
}

impl Samplers {
    /// まだ何も宣言していない。
    pub(super) const fn new() -> Samplers {
        Samplers { declared: 0, deep: 0 }
    }

    /// `index` (16 未満) を宣言したか。
    pub(super) const fn has(&self, index: u32) -> bool {
        self.declared >> index & 1 != 0
    }

    /// `index` (16 未満) を、使い道 `usage` で宣言する。
    pub(super) const fn declare(&mut self, index: u32, usage: u32) {
        self.declared |= 1 << index;
        if usage != FLAT {
            self.deep |= 1 << index;
        }
    }

    /// 標本 `index` を読む命令が座標に求める成分の位置。`extra` は w も読む命令。宣言していなければ `None`。
    pub(super) const fn coordinate(&self, index: u32, extra: bool) -> Option<u32> {
        if index > 15 || !self.has(index) {
            return None;
        }
        let places = if self.deep >> index & 1 != 0 { 0x7 } else { 0x3 };
        Some(if extra { places | EXTRA } else { places })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn a_declared_sampler_asks_for_its_own_components(index in 0_u32..16, cube in proptest::bool::ANY, extra in proptest::bool::ANY) {
            let mut samplers = Samplers::new();
            proptest::prop_assert_eq!(samplers.coordinate(index, extra), None);
            samplers.declare(index, if cube { 0x9800_0000 } else { FLAT });
            let places = samplers.coordinate(index, extra);
            proptest::prop_assert_eq!(places, Some(if cube { 0x7 } else { 0x3 } | if extra { 0x8 } else { 0 }));
        }
    }
}
