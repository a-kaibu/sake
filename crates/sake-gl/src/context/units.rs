//! テクスチャの単位の切り替えと、単位ごとに貼るもの。

use crate::framebuffer::Way;
use super::{Context, Matrices};
use crate::shared::Shared;
use crate::state::{Groups, UNITS};
use crate::texture::Textures;
use crate::format::Format;
use sake_num::{Absent, OrAbsent};
use crate::error::GlError;
use crate::command::Given;
use crate::query::Ask;
use crate::texture::blend::Env;
use crate::value::Value;

/// GL_TEXTURE_ENV_COLOR。
const ENV_COLOR: u32 = 0x2201;
use crate::texture::cloth::Cloth;
use crate::texture::Cloths;

impl Context {
    /// 今の単位が固定機能の状態を持つか。持たない単位 (9 個目から) では、テクスチャの入り切りと合わせ方は黙って変わらず、
    /// 座標の作り方は誤りになる。行列の積み場は持つが、行列と深さと今の座標は聞けない (guest/gl2units)。
    ///
    /// # 契約
    /// - 後: 単位の番号が [`UNITS`] より小さければ真 @test(sake::guests gl2units::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn has_fixed_unit(&self) -> bool {
        usize::try_from(self.groups.units.active).is_ok_and(|unit| unit < UNITS)
    }

    /// 今のテクスチャの単位を `unit` 番 (0 か 1) にする (glActiveTexture)。
    ///
    /// # 契約
    /// - 後: 単位ごとの状態・束ね・テクスチャの行列が、その単位のものになる @test(sake-gl context::tests::units_keep_their_own_state)
    pub fn activate(&mut self, unit: u32) {
        Context::trade_to(&mut self.groups, &mut self.textures, &mut self.matrices, unit);
    }

    /// [`Context::activate`] を、文脈の欄ごとに受けて行う。
    pub(crate) fn trade_to(groups: &mut Groups, textures: &mut Textures, matrices: &mut Matrices, unit: u32) {
        matrices.switch_unit(groups.units.active, unit);
        groups.switch_unit(unit);
        textures.switch_unit(unit);
    }

    /// 今の単位の合わせ方を置く (glTexEnv)。状態を持たない単位では、語を確かめるだけ。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]、範囲の外は [`GlError::InvalidValue`]
    /// - 後: 状態を持つ単位の合わせ方だけが変わる @test(sake::guests gl2units::the_default_host_matches_windows)
    pub(crate) fn set_env(&mut self, ask: Ask, value: Given) -> Result<(), GlError> {
        let fixed = self.has_fixed_unit();
        let mut env = if fixed { self.groups.env } else { Env::START };
        env.set(ask, value)?;
        if fixed {
            self.groups.env = env;
        }
        Ok(())
    }

    /// 今の単位の合わせ方の値 (glGetTexEnv)。状態を持たない単位では、合わせ方は何も書かず、色は誤りになる。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]、状態を持たない単位の色は [`GlError::InvalidOperation`]
    /// - 後: 今の値 @test(sake::guests gl2units::the_default_host_matches_windows)
    pub(crate) fn env_value(&self, ask: Ask) -> Result<Vec<Value>, GlError> {
        let color = ask.name == ENV_COLOR;
        let values = self.groups.env.get(ask)?;
        match (self.has_fixed_unit(), color) {
            (true, _) => Ok(values),
            (false, false) => Ok(Vec::new()),
            (false, true) => Err(GlError::InvalidOperation),
        }
    }

    /// 今の単位の座標の作り方の値 (glGetTexGen)。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]、状態を持たない単位は [`GlError::InvalidOperation`]
    /// - 後: 今の値 @test(sake::guests gl2units::the_default_host_matches_windows)
    pub(crate) fn gen_value(&self, ask: Ask) -> Result<Vec<Value>, GlError> {
        let values = self.groups.gens.get(ask)?;
        if self.has_fixed_unit() { Ok(values) } else { Err(GlError::InvalidOperation) }
    }

    /// 今の状態で描く画素に貼るテクスチャ。単位の番号の順。
    ///
    /// # 契約
    /// - 拒む: [`Cloth::new`] の拒む状態の単位は飛ばす
    /// - 後: 単位ごとの今の名前のテクスチャ @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    #[must_use]
    pub fn cloths<'a>(&'a self, shared: &'a Shared) -> Cloths<'a> {
        Context::woven(self.format, &self.groups, &self.textures, shared, self.framebuffers.current(Way::Draw).is_some())
    }

    /// [`Context::cloths`] を、文脈の描く値の欄だけから作るもの (形を描く間は、他の欄を書き換える)。
    ///
    /// # 契約
    /// - 後: 単位ごとの今の名前のテクスチャ @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn woven<'a>(format: Format, groups: &Groups, textures: &'a Textures, shared: &'a Shared, offscreen: bool) -> Cloths<'a> {
        (0..UNITS)
            .filter_map(|unit| {
                let own = groups.unit(unit)?;
                let bound = textures.bound_at(u32::try_from(unit).ok()?);
                let mut cloth = Cloth::new(format, groups, (unit, &own), |target| (textures.object_of(shared, &bound, target), bound.held.get(target).params))?;
                cloth.onto(offscreen);
                Some(cloth)
            })
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn cloth<'a>(&'a self, shared: &'a Shared) -> Option<Cloth<'a>> {
        self.cloths(shared).into_iter().next()
    }
}

impl Matrices {
    /// テクスチャの行列の積み場を、単位 `from` のものから `to` のものに替える。
    fn switch_unit(&mut self, from: u32, to: u32) {
        if from == to {
            return;
        }
        let (from, to) = (crate::number::index(from), crate::number::index(to));
        if self.parked.len() <= from {
            self.parked.resize_with(from.saturating_add(1), Default::default);
        }
        if let Some(slot) = self.parked.get_mut(from) {
            slot.clone_from(&self.texture);
        }
        self.texture = self.parked.get(to).cloned().absent_default(Absent::PastEnd);
    }
}
