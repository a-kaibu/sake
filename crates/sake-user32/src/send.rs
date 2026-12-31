//! ウィンドウの手続きへの送り ([`Send`]・[`Lend`]) の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::args::Lresult;
use sake::win::error::WinError;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::state;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_user32_core::send::{Lend, Lent, Send};

use crate::User;

impl Carry<User> for Send {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Lresult, N>, End> {
        crate::api::send(ctx, self.hwnd, self.message.0, Arg::Value(self.wparam.0), Arg::Value(self.lparam.0), keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Lresult, End> {
        arrived.result().map(Lresult)
    }
}

impl Carry<User> for Lend {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Lent, N>, End> {
        if self.clears_error {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        crate::api::send(ctx, self.hwnd, self.message.0, Arg::Value(self.wparam.0), Arg::Block(self.block), keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Lent, End> {
        match arrived {
            Arrived::Returned(result, blocks) => Ok(Lent { result: Lresult(result), block: blocks.first().cloned().absent(Absent::Empty, Vec::new()) }),
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Woken(_) => Err(state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
