//! ウィンドウの手続きへの送り ([`Send`]) の運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::args::{Hwnd, Lresult};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use sake_user32_core::send::{Send, Windows};

use crate::User;
use crate::seat::WindowTable;

impl Carry<User> for Send {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Lresult, N>, End> {
        crate::api::send(ctx, self.hwnd, self.message.0, Arg::Value(self.wparam.0), Arg::Value(self.lparam.0), keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Lresult, End> {
        arrived.result().map(Lresult)
    }
}

impl Windows for WindowTable {
    fn thread_of(&self, hwnd: Hwnd) -> Option<kome::ThreadId> {
        self.get(&hwnd).map(|window| window.thread)
    }
}
