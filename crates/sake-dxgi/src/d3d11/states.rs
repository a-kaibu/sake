//! 状態の物 (混ぜ方・深さとステンシル・塗り方・標本の取り方)。
//!
//! 実機 (guest/d3d11make.golden): 説明は使わない欄を決まった値に直して持ち、直した説明が同じなら同じ物を返す。

pub(crate) use sake_d3d11_core::object::parts::State;
use super::Kind as Child;
use sake_d3d11_core::states::Class;
use crate::dxgi::object::Kind;
use sake_d3d11_core::lives::Id;
use crate::dxgi::Dxgi;
pub(super) use sake_d3d11_core::object::describing::{blend_desc, blend_desc1, blend_desc10, blend_desc101, depth_desc, raster_desc, raster_desc1, raster_desc2, sampler_desc};

impl Dxgi {
    /// 番号 `id` の、種類 `class` の状態。
    pub(super) fn state_of(&self, id: Id, class: Class) -> Option<&State> {
        let Kind::Child(Child::State(state)) = &self.object(id).ok()?.kind else {
            return None;
        };
        (state.class == class).then_some(state)
    }
}
