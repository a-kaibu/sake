//! ウィンドウの手続きへの送り ([`Send`]) の運び方。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{Hwnd, Lresult};
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use sake::win::step::{Carry, Returned};
use sake_user32_core::send::{Send, Windows};

use crate::User;
use crate::seat::WindowTable;

impl Carry<User> for Send {
    fn carry(self, ctx: &mut Ctx<'_, '_, User>, then: Then) -> Result<Reply, End> {
        crate::api::send(ctx, self.hwnd, self.message.0, Arg::Value(self.wparam.0), Arg::Value(self.lparam.0), then)
    }

    fn received((result, _): Returned<'_>) -> Result<Lresult, End> {
        Ok(Lresult(result))
    }
}

impl Windows for WindowTable {
    fn thread_of(&self, hwnd: Hwnd) -> Option<kome::ThreadId> {
        self.get(&hwnd).map(|window| window.thread)
    }
}
