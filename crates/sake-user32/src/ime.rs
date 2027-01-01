//! スレッドの IME の入り切り (user32 の WINNLSEnableIME)。既定の IME のウィンドウは [`super::imewnd`]、入力文脈の変化の知らせは imm32。
//! 規則は [`sake_user32_core::imeswitch`]。
use core::fmt::Debug;

use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_kernel32_core::codepage::CodePage as AnsiPage;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_user32_core::imeswitch::{Announce, EnableIme, Enabling};
use sake_user32_core::imestatus::winnls_get_enable_status;
use sake_user32_core::stray::Strays;

use crate::seq::{self, Done, ISC_SHOWUIALL, Step, WM_IME_SETCONTEXT, Words};
use crate::{Hwnd, User};

/// IME の入り切りの関数。
pub static APIS: [Api; 2] = [
    row!(User32, "WINNLSEnableIME", narrow step(enabling) EnableIme, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "WINNLSGetEnableStatus", pure(code_page) winnls_get_enable_status),
];

/// WINNLSEnableIME の借りる状態。
fn enabling<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Enabling<'a> {
    let thread = ctx.thread();
    let (user, _, core, _) = ctx.layers();
    let (focus, started) = user.queues.get(&thread).map(|queue| (queue.focus.hwnd(), queue.ime_started)).absent(Absent::NotFound, (None, false));
    let announced = user.queues.ime_started();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    Enabling { page: core.code_page, ime: &mut user.ime, windows: &user.windows, strays, thread, focus, started, announced }
}

impl Carry<User> for Announce {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        let thread = ctx.thread();
        super::msg::ensure_queue_in(ctx, thread)?;
        super::msg::queue(ctx.dll_mut(), thread)?.ime_started = true;
        let context = |active| Step::tell(self.target, Words { message: WM_IME_SETCONTEXT, wparam: active, lparam: ISC_SHOWUIALL });
        let last = if self.first { Step::Error(WinError::INVALID_HANDLE) } else { Step::Succeed };
        seq::run(ctx, thread, vec![Step::Succeed, context(0), context(1), last], Done::Value(self.was)).map(Carried::Later)
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("IME の知らせの列は、入り切りの処理に戻らない"))
    }
}

impl User {
    /// ウィンドウ `hwnd` の入力文脈を ImmAssociateContext(ウィンドウ, NULL) で外したか (WM_IME_SETCONTEXT の既定の処理は、外したウィンドウには
    /// WM_IME_NOTIFY を送らない。Windows 実機 guest/showpopcap.golden)。
    ///
    /// # 契約
    /// - 後: 外して付け直していなければ真 @test(sake::guests showpopcap::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn ime_detached(&self, hwnd: Hwnd) -> bool {
        self.ime_contexts.get(&hwnd) == Some(&0)
    }
}

/// WINNLSGetEnableStatus の借りる状態。
fn code_page(ctx: &mut Ctx<'_, '_, User>) -> AnsiPage {
    let (_, _, core, _) = ctx.layers();
    core.code_page
}
