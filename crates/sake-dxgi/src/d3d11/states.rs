//! 状態の物 (混ぜ方・深さとステンシル・塗り方・標本の取り方) を作り、説明を尋ねる方法。
//!
//! 実機 (guest/d3d11make.golden): 説明は使わない欄を決まった値に直して持ち、直した説明が同じなら同じ物を返す。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::ComObject;
use super::Kind as Child;
use super::create::{failed, words};
use sake_d3d11_core::describe::Refused;
use sake_d3d11_core::states::{Class, blend, blend1, blend10, depth, described10, described101, raster, raster2, sampler};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::object::{Kind, face, place, put, put_words};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;
use crate::dxgi::{Dxgi, S_FALSE};
use sake::win::ole32::com::S_OK;
mod making;
mod describing;
pub(super) use making::*;
pub(super) use describing::*;

/// 状態の物。
#[derive(Debug, PartialEq, Eq, Save)]
pub(crate) struct State {
    /// 種類。
    #[save(1)]
    pub(crate) class: Class,
    /// 作った装置。
    #[save(2)]
    device: Id,
    /// 直した説明の語 (混ぜ方と塗り方は版 1 の説明)。
    #[save(3)]
    pub(crate) desc: Vec<u32>,
}

impl Dxgi {
    /// 同じ装置の、直した説明が同じ状態の番号。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 見せる参照か結び付きの残る、等しい状態 @test(sake::guests d3d11make::the_default_host_matches_windows)
    fn state_like(&self, state: &State) -> Option<Id> {
        self.find(|object| matches!(&object.kind, Kind::Child(Child::State(known)) if known == state))
    }

    /// 番号 `id` の、種類 `class` の状態。
    pub(super) fn state_of(&self, id: Id, class: Class) -> Option<&State> {
        let Kind::Child(Child::State(state)) = &self.object(id).ok()?.kind else {
            return None;
        };
        (state.class == class).then_some(state)
    }
}
