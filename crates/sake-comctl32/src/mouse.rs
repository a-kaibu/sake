//! マウスの離れの追跡の表と、その頼みの運び方 ([`sake_comctl32_core::mouse`])。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::mouse::{Track, TrackMouseEvent};
use sake_save::Save;

use crate::{Comctl32, needs};

/// マウスの離れの追跡の関数。
pub static APIS: [Api; 1] = [api!(Comctl32, "_TrackMouseEvent", narrow step(needs::stateless) TrackMouseEvent)];

impl Carry<Comctl32> for Track {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        needs::track_mouse(ctx, self.0.get()).map(Carried::Later)
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("user32 に任せた関数が続きに戻った"))
    }
}
