//! 描いた後の頼み [`Shown`] の運び方: 画素を書いた面を画面に見せ、表から外したものを返す。

use core::fmt::Debug;

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_ddraw_core::draw::Shown;
use sake_save::Save;

use super::Ddraw;
use super::screen::present;

/// 画素を書いた面を順に見せ、表から外したものを返す。
pub(super) fn carry_out(ctx: &mut Ctx<'_, '_, Ddraw>, Shown { present: surfaces, free }: Shown) -> Result<(), End> {
    for surface in surfaces {
        present(ctx, surface)?;
    }
    super::refs::free(ctx, free)
}

impl Carry<Ddraw> for Shown {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Ddraw>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        carry_out(ctx, self)?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済む描画の後の頼みに、後からの知らせが届いた"))
    }
}
