//! テクスチャの単位の切り替えと、単位ごとに貼るもの。

use crate::framebuffer::Way;
use super::{Context, Matrices};
use crate::shared::Shared;
use crate::state::Groups;
use crate::texture::Textures;
use crate::format::Format;
use crate::texture::cloth::Cloth;

impl Context {
    /// 今のテクスチャの単位を `unit` 番 (0 か 1) にする (glActiveTexture)。
    ///
    /// # 契約
    /// - 後: 単位ごとの状態・束ね・テクスチャの行列が、その単位のものになる @test(sake-gl context::tests::units_keep_their_own_state)
    pub const fn activate(&mut self, unit: u32) {
        Context::trade_to(&mut self.groups, &mut self.textures, &mut self.matrices, unit);
    }

    /// [`Context::activate`] を、文脈の欄ごとに受けて行う。
    pub(crate) const fn trade_to(groups: &mut Groups, textures: &mut Textures, matrices: &mut Matrices, unit: u32) {
        if groups.other.active != unit {
            groups.switch_unit();
            textures.switch_unit();
            core::mem::swap(&mut matrices.texture, &mut matrices.other_texture);
        }
    }

    /// 今の状態で描く画素に貼る、単位ごとのテクスチャ。
    ///
    /// # 契約
    /// - 拒む: [`Cloth::new`] の拒む状態の単位は `None`
    /// - 後: 単位ごとの今の名前のテクスチャ @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    #[must_use]
    pub fn cloths<'a>(&'a self, shared: &'a Shared) -> [Option<Cloth<'a>>; 2] {
        Context::woven(self.format, &self.groups, &self.textures, shared, self.framebuffers.current(Way::Draw).is_some())
    }

    /// [`Context::cloths`] を、文脈の描く値の欄だけから作るもの (形を描く間は、他の欄を書き換える)。
    ///
    /// # 契約
    /// - 後: 単位ごとの今の名前のテクスチャ @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn woven<'a>(format: Format, groups: &Groups, textures: &'a Textures, shared: &'a Shared, offscreen: bool) -> [Option<Cloth<'a>>; 2] {
        [0, 1].map(|unit| {
            let mut own = *groups;
            let mut bound = textures.bound();
            if own.other.active != unit {
                own.switch_unit();
                bound = textures.other_bound();
            }
            let mut cloth = Cloth::new(format, &own, |target| (textures.object_of(shared, &bound, target), bound.held.get(target).params));
            if let Some(cloth) = &mut cloth {
                cloth.onto(offscreen);
            }
            cloth
        })
    }

    #[cfg(test)]
    pub(crate) fn cloth<'a>(&'a self, shared: &'a Shared) -> Option<Cloth<'a>> {
        let [cloth, _] = Context::layered(self.cloths(shared));
        cloth
    }
}
