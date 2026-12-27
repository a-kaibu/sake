//! 画面の大きさを替える ([`sake_user32_core::screenchange`] の見る画面とウィンドウ) と、その WM_DISPLAYCHANGE。

use core::fmt::Debug;

use kome::ThreadId;
use sake::end::End;
use sake::run::Screen;
use sake::win::args::Lresult;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_gdi32::windowed::WindowSurfaces;
use sake_save::Save;
use sake_user32_core::screenchange::{Announce, Monitor, Tops, View};
use sake_user32_core::screenmode::Screens;

use crate::User;
use crate::family::listed;

/// WM_DISPLAYCHANGE。
pub(crate) const WM_DISPLAYCHANGE: u32 = 0x007E;

/// 呼んだスレッドと、切り替える画面とウィンドウ。
struct Desk<'a> {
    user: &'a mut User,
    surfaces: &'a mut WindowSurfaces,
    thread: ThreadId,
}

/// 画面の幅と高さの語。
const fn pixels(screen: Screen) -> (u32, u32) {
    let (width, height) = screen.size();
    (width.cast_unsigned(), height.cast_unsigned())
}

impl Monitor for Desk<'_> {
    fn screens(&self) -> Screens {
        Screens { now: pixels(self.user.desktop.screen()), home: pixels(self.user.desktop.home) }
    }

    fn measured(&self, size: (u32, u32)) -> bool {
        Screen::ALL.into_iter().any(|screen| pixels(screen) == size)
    }

    fn tops(&self) -> Tops {
        let mut tops = self.user.windows.iter().filter(|(_, window)| listed(window.family));
        match (tops.next(), tops.next()) {
            (None, _) => Tops::Empty,
            (Some((hwnd, window)), None) => Tops::One { hwnd: *hwnd, own: window.thread == self.thread, visible: window.visible() },
            (Some(_), Some(_)) => Tops::Several,
        }
    }

    fn switch(&mut self, size: (u32, u32)) {
        if let Some(screen) = Screen::ALL.into_iter().find(|screen| pixels(*screen) == size) {
            self.user.desktop.switch(self.surfaces, screen);
        }
    }
}

/// 切り替えの借りる状態。
pub(super) fn changer<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let (thread, process, wide_program) = (ctx.thread(), ctx.process(), ctx.view().is_wide());
    let (user, gdi, _, env) = ctx.layers();
    View { monitor: Box::new(Desk { user, surfaces: &mut gdi.windows, thread }), wide_program, guest: Guest::new(env, process) }
}

impl Carry<User> for Announce {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Lresult, N>, End> {
        ctx.set_last_error(WinError::SUCCESS)?;
        crate::api::send(ctx, self.hwnd, WM_DISPLAYCHANGE, Arg::Value(self.bits), Arg::Value(self.size), keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Lresult, End> {
        arrived.result().map(Lresult)
    }
}
