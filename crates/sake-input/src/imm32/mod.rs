//! imm32 (IME の入力文脈) の関数の表と、状態を借りるビューと、頼みを運ぶ殻。処理は [`sake_imm32_core`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::args::Lresult;
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake::win::error::WinError;
use sake_imm32_core::context::{Contexts, imm_associate_context, imm_get_context, imm_release_context};
use sake_imm32_core::status::notify::{ImmSetCompositionFontA, ImmSetConversionStatus, ImmSetOpenStatus, Notice};
use sake_imm32_core::status::{imm_get_conversion_status, imm_get_default_ime_wnd, imm_get_open_status};
use sake_imm32_core::window::Imm;
use sake_save::Save;
use sake_user32::User;
use sake_user32::desk::Desk;
use sake_user32_core::send::Send;

/// imm32 の状態。
#[derive(Debug, Default, Save)]
pub struct Imm32 {
    /// 入力文脈。
    contexts: Contexts,
}

sake::win::leaf::leaf!(Imm32, Imm32, over Desk);

/// 32 ビットのプログラムの呼び出しだけを扱う行。
const fn narrow(api: Api) -> Api {
    Api { widths: Widths::Narrow, ..api }
}

/// 関数の借りる状態。
fn imm<'a>(ctx: &'a mut Ctx<'_, '_, Imm32>) -> Imm<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (imm, desk, core, env) = ctx.layers();
    Imm { contexts: &mut imm.contexts, desk: &mut desk.user, thread, page: core.code_page, guest: Guest::new(env, process) }
}

/// この DLL の関数の表。
static APIS: [Api; 9] = [
    api!(Imm32, "ImmGetContext", pure(imm) imm_get_context),
    api!(Imm32, "ImmReleaseContext", pure(imm) imm_release_context),
    api!(Imm32, "ImmAssociateContext", narrow pure(imm) imm_associate_context),
    api!(Imm32, "ImmGetOpenStatus", narrow pure(imm) imm_get_open_status),
    narrow(api!(Imm32, "ImmSetOpenStatus", step(imm) ImmSetOpenStatus)),
    api!(Imm32, "ImmGetConversionStatus", narrow pure(imm) imm_get_conversion_status),
    narrow(api!(Imm32, "ImmSetConversionStatus", step(imm) ImmSetConversionStatus)),
    narrow(api!(Imm32, "ImmSetCompositionFontA", step(imm) ImmSetCompositionFontA)),
    api!(Imm32, "ImmGetDefaultIMEWnd", narrow pure(imm) imm_get_default_ime_wnd),
];

static TABLES: &[&[Api]] = &[&APIS];

impl sake::win::ctx::SetsLastError for Imm32 {}

impl Carry<Imm32> for Notice {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Imm32>, keep: Keep<N>) -> Result<Carried<Lresult, N>, End> {
        ctx.set_last_error(WinError::SUCCESS)?;
        self.0.carry(&mut ctx.on::<User>(), keep)
    }

    fn received(arrived: Arrived<'_>) -> Result<Lresult, End> {
        <Send as Carry<User>>::received(arrived)
    }
}
