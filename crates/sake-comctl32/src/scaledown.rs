//! `LoadIconWithScaleDown` の表と、その頼みの運び方 ([`sake_comctl32_core::scaledown`])。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::scaledown::{LoadIconWithScaleDown, LoadScaled};
use sake_save::Save;
use sake_user32::User;

use crate::Comctl32;

/// アイコンを縮めて読む関数。
pub static APIS: [Api; 1] = [api!(Comctl32, "LoadIconWithScaleDown", step(super::needs::guest) LoadIconWithScaleDown)];

impl Carry<Comctl32> for LoadScaled {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Option<u32>, N>, End> {
        let Self { module, name, size } = self;
        Ok(match sake_user32::scaledicon::load(&mut ctx.on::<User>(), "LoadIconWithScaleDown", (module, name), size)? {
            Ok(loaded) => Carried::Now(loaded, keep),
            Err(reply) => Carried::Later(reply),
        })
    }

    fn received(_: Arrived<'_>) -> Result<Option<u32>, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
