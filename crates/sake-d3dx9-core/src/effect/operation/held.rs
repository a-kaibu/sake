//! 効果がゲストに持たせているもの。

use sake_winapi::step::Halt;

use super::{EffectCase, Sort, refused};
use crate::effect::Effect;
use crate::effect::written::Patch;

/// 置いた写し。
#[derive(Clone, Copy, Debug)]
pub struct Kept {
    /// 値の語の場所。
    pub at: u32,
    /// 写しの番地。
    pub address: u32,
}

impl Effect {
    /// 持っているテクスチャ (引数の逆の順、guest/d3dxfxapply.golden)。
    pub(super) fn textures(&self) -> Vec<u32> {
        let mut held = Vec::new();
        for (index, parameter) in (0..).zip(&self.table.parameters).collect::<Vec<(u32, _)>>().into_iter().rev() {
            if self.table.sort(index) == Sort::Texture {
                let at = sake_num::host_len(parameter.at);
                held.extend(self.values.all().get(at).copied().filter(|object| *object != 0));
            }
        }
        held
    }
}

impl Effect {
    /// 忘れる時に手放すもの。テクスチャと、確かめる前に置く頂点の宣言。
    /// `index` の引数が、SetRawValue で書いたオブジェクトのものでないか。
    pub(super) fn untouched(&self, index: u32) -> Result<(), Halt> {
        let owner = crate::effect::usage::owner(&self.table, index);
        if owner.is_some_and(|owner| self.overwritten.contains(&owner)) {
            return Err(refused(EffectCase::RawObject));
        }
        Ok(())
    }

    pub(super) fn held_objects(&self) -> Vec<u32> {
        let mut held = self.textures();
        held.extend(self.probe);
        held
    }

    /// 値の語 `at` に写しの番地 `address` を置き、前の写しの番地を返す。
    ///
    /// @test(effect::tests::a_new_copy_hands_back_the_old_one)
    pub fn keep_copy(&mut self, Kept { at, address }: Kept) -> Option<u32> {
        let start = sake_num::host_len(at);
        // 値の語の外の写しは置かない (写しを頼む時に確かめた場所)。
        let stored = self.values.store(start..start.saturating_add(1), vec![Patch { word: at, bits: address, ..Patch::WHOLE }]);
        debug_assert!(stored.is_some());
        self.copies.insert(at, address)
    }
}
