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
use crate::text::Text;

use sake_kernel32_core::codepage::CodePage;
use sake_user32_core::accel::calls::{self, Accelerating};
use sake_user32_core::accel::load::{LoadAccelerators, Loading};
use sake_user32_core::accel::keys::{Input, first_match, typed, typed_bytes};
use sake_user32_core::accel::route::{Act, FROM_ACCELERATOR, Lost, Target, place, searches_system_menu, stage};
use sake_user32_core::accel::{FALT, FCONTROL, FSHIFT};
use sake_user32_core::keys::{VK_CONTROL, VK_MENU, VK_SHIFT};
use sake::end::End;
use sake::win::args::Haccel;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::Guest;
use sake::win::{Reply, portable::MsgAt, state};

use super::Hwnd;
use super::frame::FirstUse;
use super::input::api::WM_CHAR;

/// WM_KEYDOWN。
const WM_KEYDOWN: u32 = 0x0100;
/// WM_SYSKEYDOWN。
const WM_SYSKEYDOWN: u32 = 0x0104;
/// WM_SYSCHAR。
const WM_SYSCHAR: u32 = 0x0106;
/// WS_MINIMIZE。
pub(crate) const WS_MINIMIZE: u32 = 0x2000_0000;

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

/// アクセラレータの表の関数。
pub static APIS: [Api; 9] = [
    row!(User32, "CreateAcceleratorTableA", pure(accelerating) calls::create_accelerator_table_a, FirstUse::CALLED),
    row!(User32, "CreateAcceleratorTableW", pure(accelerating) calls::create_accelerator_table_w, FirstUse::CALLED),
    row!(User32, "LoadAcceleratorsA", narrow step(loading) LoadAccelerators<false>, FirstUse::CALLED),
    row!(User32, "LoadAcceleratorsW", narrow step(loading) LoadAccelerators<true>, FirstUse::CALLED),
    row!(User32, "CopyAcceleratorTableA", pure(accelerating) calls::copy_accelerator_table_a, FirstUse::CALLED),
    row!(User32, "CopyAcceleratorTableW", pure(accelerating) calls::copy_accelerator_table_w, FirstUse::CALLED),
    row!(User32, "DestroyAcceleratorTable", pure(accelerating) calls::destroy_accelerator_table, FirstUse::CALLED),
    row!(User32, "TranslateAcceleratorA", portable translate_accelerator_a, FirstUse::CALLED),
    row!(User32, "TranslateAcceleratorW", portable translate_accelerator_w, FirstUse::CALLED),
];

/// 行き先を決められない訳の止まり方。
fn lost(api: &'static str, lost: Lost) -> End {
    match lost {
        Lost::Destroyed => unsupported(api, User32Case::DestroyedWindowMenu),
        Lost::TooMany => unsupported(api, User32Case::TooManyItems),
        Lost::Orphan => state("最上段のポップアップに見つからない項目"),
    }
}

/// 番号 `cmd` を、ウィンドウのメニューの行と、無ければシステムメニューから探す。
///
/// # 契約
/// - 拒む: [`place`]・[`super::menu::system::system_bar`] の拒むものなら `End`
/// - 後: 番号 0 か、どちらにも無ければ `None` @test(sake::guests accelkeys::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 全てのウィンドウの初めのシステムメニューを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u16) -> Result<Option<Route>, End>)]
fn route(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, cmd: u16) -> Result<Option<Route>, End> {
    let Some(window) = ctx.dll().window(hwnd.0).filter(|_| cmd != 0) else { return Ok(None) };
    let searched = searches_system_menu(ctx.dll().menus.system_of(hwnd).is_some(), window.style, cmd);
    if let Some(menu) = ctx.dll().bars.handle(hwnd)
        && let Some(position) = place(&ctx.dll().menus, menu, cmd).map_err(|why| lost(api, why))?
    {
        return Ok(Some(Route { hwnd, cmd, menu, system: false, position }));
    }
    if !searched {
        return Ok(None);
    }
    let menu = super::menu::system::system_bar(ctx, api, hwnd)?;
    Ok(place(&ctx.dll().menus, menu, cmd).map_err(|why| lost(api, why))?.map(|position| Route { hwnd, cmd, menu, system: true, position }))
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

/// TranslateAcceleratorA の、`pages` の文字を読む [`translate`]。
///
/// # 契約
/// - 拒む: [`translate`] の拒むもの
/// - 後: [`translate`] を ANSI の文字で @test(sake::guests translateaccel::the_default_host_matches_windows) @test(sake::guests accelansi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Haccel, MsgAt)) -> Result<Reply, End>)]
fn translate_accelerator_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Haccel, MsgAt)) -> Result<Reply, End> {
    let text = Text::Ansi(ctx.core().code_page);
    translate(ctx, "TranslateAcceleratorA", args, text)
}

/// TranslateAcceleratorW。
///
/// # 契約
/// - 拒む: [`translate`] の拒むもの
/// - 後: [`translate`] を wParam の全体を UTF-16 の文字として @test(sake::guests accelkeys::the_default_host_matches_windows) @test(sake::guests accelansi::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Haccel, MsgAt)) -> Result<Reply, End>)]
fn translate_accelerator_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Haccel, MsgAt)) -> Result<Reply, End> {
    translate(ctx, "TranslateAcceleratorW", args, Text::Wide)
}

/// キーのメッセージを表の行に合わせ、合えばウィンドウへ WM_COMMAND か WM_SYSCOMMAND を送る。`text` は WM_CHAR と WM_SYSCHAR の
/// wParam の文字の読み方。
///
/// # 契約
/// - 拒む: 読めない MSG、他のスレッドのウィンドウ、メニューに番号のある最小化したウィンドウ、[`route`] の拒むもの、列を処理できなければ `End`
/// - 後: 答えと送るメッセージはモジュールの説明の通り @test(sake::guests translateaccel::the_default_host_matches_windows) @test(sake::guests accelkeys::the_default_host_matches_windows)
/// - 順序: WM_INITMENU → WM_INITMENUPOPUP → WM_COMMAND か WM_SYSCOMMAND → WM_UNINITMENUPOPUP @test(sake::guests translateaccel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, Haccel, MsgAt), Text) -> Result<Reply, End>)]
fn translate(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, table, msg): (Hwnd, Haccel, MsgAt), text: Text) -> Result<Reply, End> {
    let at = ctx.at();
    let Ok(posted) = crate::msg::read_msg(ctx, msg)? else {
        return Err(unsupported(api, User32Case::UnreadableMsg));
    };
    let message = posted.message;
    if !matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR | WM_SYSCHAR) || hwnd.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let wparam = crate::message::words(api, posted)?.wparam;
    let Some(window) = ctx.dll().window(hwnd.0) else {
        return super::imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(0));
    };
    let Some(rows) = ctx.dll().accels.rows(table.0) else {
        return ctx.fail(WinError::INVALID_ACCEL_HANDLE, 0);
    };
    let input = match (message, text) {
        (WM_KEYDOWN | WM_SYSKEYDOWN, _) => Some(Input::Virtual(wparam)),
        (_, Text::Wide) => Some(Input::Char(wparam)),
        (_, Text::Ansi(pages)) => typed_bytes(pages, wparam, message == WM_SYSCHAR).map(|bytes| Input::Char(typed(pages, bytes))),
    };
    let keys = ctx.dll().queues.get(&at.thread).map(|queue| &queue.keys);
    let held = [(VK_SHIFT, FSHIFT), (VK_CONTROL, FCONTROL), (VK_MENU, FALT)].iter().fold(0, |held, &(vk, flag)| if keys.is_some_and(|keys| keys.down(vk)) { held | flag } else { held });
    let Some(cmd) = input.and_then(|input| first_match(rows, input, held)) else {
        return Ok(Reply::Return(0));
    };
    if window.thread != at.thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    let minimized = window.style & WS_MINIMIZE != 0;
    let target = hwnd;
    let steps = match route(ctx, api, target, cmd)? {
        None => vec![Step::Send(Send::values(target, Words { message: WM_COMMAND, wparam: FROM_ACCELERATOR | u32::from(cmd), lparam: 0 }))],
        Some(_) if minimized => return Err(unsupported(api, User32Case::MinimizedWindow)),
        Some(route) => vec![Step::Send(Send::values(target, Words { message: WM_INITMENU, wparam: route.menu, lparam: 0 })), Step::Accelerate(route, Stage::Open)],
    };
    seq::run(ctx, at.thread, steps, Done::Value(1))
}
