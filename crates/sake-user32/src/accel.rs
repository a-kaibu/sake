//! アクセラレータ: 表の関数の借りる状態と表の行、キーのメッセージを表に合わせて送る
//! TranslateAcceleratorA・TranslateAcceleratorW。表、行の読み書き、合い方、メニューの段は [`sake_user32_core::accel`]。
//!
//! Windows 実機 (guest/translateaccel.golden・accelkeys.golden・accelansi.golden・accelinit.golden、日本語版は accelkeys.ja-golden・
//! accelansi.ja-golden) で測った: WM_KEYDOWN・WM_SYSKEYDOWN・WM_CHAR・WM_SYSCHAR の他は何も見ずに 0。次に、NULL のウィンドウは (表が NULL
//! でも消した表でも) 0。ここまで最後のエラーは変えない。次に、壊したウィンドウは ERROR_INVALID_WINDOW_HANDLE、表でない値は
//! ERROR_INVALID_ACCEL_HANDLE で 0。

pub use sake_user32_core::accel::Accels;
pub(crate) use sake_user32_core::accel::route::{Route, Stage, WM_COMMAND, WM_INITMENU, WM_INITMENUPOPUP, WM_UNINITMENUPOPUP};
use crate::User;
use crate::cases::User32Case;
use crate::seq::{self, Done, Send, Step, Words};

use core::fmt::Debug;

use sake_kernel32_core::codepage::CodePage;
use sake_save::Save;
use sake_user32_core::accel::calls::{self, Accelerating};
use sake_user32_core::accel::load::{LoadAccelerators, Loading};
use sake_user32_core::accel::route::{Act, Lost, Target, stage};
use sake_user32_core::accel::translate::{AccelAsk, TranslateAcceleratorA, TranslateAcceleratorW, Translating};
use sake_user32_core::stray::Strays;
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake::win::state;

use super::frame::FirstUse;

/// 表の関数の借りる状態。
fn accelerating<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Accelerating<'a> {
    let pages: CodePage = ctx.core().code_page;
    let (user, core, env) = ctx.parts();
    let process = core.process;
    Accelerating { accels: &mut user.accels, guest: Guest::new(env, process), pages }
}

/// LoadAcceleratorsA・W の借りる状態。
fn loading<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Loading<'a> {
    let (user, core, env) = ctx.parts();
    let (process, image_base) = (core.process, core.image_base);
    Loading { accels: &mut user.accels, guest: Guest::new(env, process), image_base }
}

/// TranslateAccelerator の借りる状態。
fn translating<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Translating<'a> {
    let (thread, pages, process) = (ctx.thread(), ctx.core().code_page, ctx.process());
    let (user, _, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    let keys = user.queues.get(&thread).map(|queue| &queue.keys);
    Translating { windows: &user.windows, strays, menus: &user.menus, bars: &user.bars, accels: &user.accels, keys, thread, guest: Guest::new(env, process), pages }
}

impl Carry<User> for AccelAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        match self {
            AccelAsk::SystemBar { hwnd } => {
                let api = keep.api();
                Ok(Carried::Now(super::menu::system::system_bar(ctx, api, hwnd)?, keep))
            }
            AccelAsk::Run { hwnd, message, wparam, route } => {
                let mut steps = vec![Step::Send(Send::values(hwnd, Words { message, wparam, lparam: 0 }))];
                if let Some(route) = route {
                    steps.push(Step::Accelerate(route, Stage::Open));
                }
                let thread = ctx.thread();
                Ok(Carried::Later(seq::run(ctx, thread, steps, Done::Value(1))?))
            }
        }
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("送る列は、アクセラレータの処理に戻らない"))
    }
}

/// アクセラレータの表の関数。
pub static APIS: [Api; 9] = [
    row!(User32, "CreateAcceleratorTableA", pure(accelerating) calls::create_accelerator_table_a, FirstUse::CALLED),
    row!(User32, "CreateAcceleratorTableW", pure(accelerating) calls::create_accelerator_table_w, FirstUse::CALLED),
    row!(User32, "LoadAcceleratorsA", narrow step(loading) LoadAccelerators<false>, FirstUse::CALLED),
    row!(User32, "LoadAcceleratorsW", narrow step(loading) LoadAccelerators<true>, FirstUse::CALLED),
    row!(User32, "CopyAcceleratorTableA", pure(accelerating) calls::copy_accelerator_table_a, FirstUse::CALLED),
    row!(User32, "CopyAcceleratorTableW", pure(accelerating) calls::copy_accelerator_table_w, FirstUse::CALLED),
    row!(User32, "DestroyAcceleratorTable", pure(accelerating) calls::destroy_accelerator_table, FirstUse::CALLED),
    row!(User32, "TranslateAcceleratorA", step(translating) TranslateAcceleratorA, FirstUse::CALLED),
    row!(User32, "TranslateAcceleratorW", step(translating) TranslateAcceleratorW, FirstUse::CALLED),
];

/// 行き先を決められない訳の止まり方。
fn lost(api: &'static str, lost: Lost) -> End {
    match lost {
        Lost::Destroyed => unsupported(api, User32Case::DestroyedWindowMenu),
        Lost::TooMany => unsupported(api, User32Case::TooManyItems),
        Lost::Orphan => state("最上段のポップアップに見つからない項目"),
    }
}

/// WM_INITMENU を送った後の段 `at` を、そのときのメニューとウィンドウの状態で送る段にする。
///
/// # 契約
/// - 拒む: [`stage`] の拒むもの
/// - 後: 知らせの手続きがウィンドウを壊していれば何も送らない。他は [`stage`] のする事 @test(sake::guests accelinit::the_default_host_matches_windows)
pub fn stage_steps(user: &User, route: Route, at: Stage) -> Result<Vec<Step>, End> {
    let Some(window) = user.window(route.hwnd.0) else {
        return Ok(Vec::new());
    };
    let target = Target { style: window.style, captured: user.desktop.capture.is_some() };
    let acts = stage(&user.menus, route, at, target).map_err(|why| lost("TranslateAccelerator", why))?;
    Ok(acts
        .into_iter()
        .map(|act| match act {
            Act::Send { message, wparam, lparam } => Step::Send(Send::values(route.hwnd, Words { message, wparam, lparam })),
            Act::Then(next) => Step::Accelerate(route, next),
        })
        .collect())
}
