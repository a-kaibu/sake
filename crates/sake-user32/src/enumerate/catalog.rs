//! 列挙の core の見る状態と、呼び返しの頼みの果たし方。

use core::fmt::Debug;

use kome::ThreadId;
use sake::end::End;
use sake::run::CodePage;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::Reply;
use sake_save::Save;
use sake_user32_core::enumwindows::{Catalog, EnumAsk, EnumReply, View};
use sake_user32_core::windows::Windows;
use sake_winapi::step::Halt;

use crate::{Hwnd, User};

impl Catalog for User {
    fn windows(&self) -> &Windows {
        &self.windows
    }

    fn has_list(&self) -> bool {
        crate::inherited::has_list(self)
    }

    fn is_list_window(&self, hwnd: Hwnd) -> bool {
        self.roles.of(hwnd).combo_list()
    }

    fn listing(&self) -> Vec<Hwnd> {
        User::listing(self)
    }

    fn ime_listed(&mut self, thread: ThreadId, japanese: bool) -> Result<Vec<Hwnd>, Halt> {
        crate::imewnd::listed(self, thread, japanese).map_err(Halt::Exhausted)
    }

    fn queued(&self, thread: ThreadId) -> bool {
        self.queues.contains(&thread)
    }
}

/// 列挙の借りる状態。
pub(crate) fn walking<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let thread = ctx.thread();
    let japanese = ctx.core().code_page == CodePage::Japanese;
    View { catalog: ctx.dll_mut(), thread, japanese }
}

impl Carry<User> for EnumAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<EnumReply, N>, End> {
        match self {
            Self::Thread(id) => {
                let found = ctx.thread_numbered(id);
                Ok(Carried::Now(EnumReply::Thread(found), keep))
            }
            Self::Call { target, hwnd, data } => {
                let args = vec![Arg::Value(hwnd.0), Arg::Value(data)];
                Ok(Carried::Later(Reply::Call(Callback { target: target.get(), args: args.into(), then: keep.then() })))
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<EnumReply, End> {
        arrived.result().map(EnumReply::Returned)
    }
}
