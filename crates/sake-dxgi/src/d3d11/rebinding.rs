//! 命令を出して口から外れた物を手放す頼み ([`Rebinding`]) の運び方。その場で済む。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_d3d11_core::object::binding::Rebinding;
use sake_save::Save;

use super::command::submit;
use crate::dxgi::Dxgi;
use crate::dxgi::object::let_go;

/// 命令の失敗に付ける名前。
const API: &str = "ID3D11DeviceContext";

impl Carry<Dxgi> for Rebinding {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dxgi>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        for command in self.commands {
            submit(ctx, API, self.context, command)?;
        }
        self.released.into_iter().try_for_each(|id| let_go(ctx, id))?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("命令と手放しの頼みは後から届かない"))
    }
}
