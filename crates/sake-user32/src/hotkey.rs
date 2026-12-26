//! RegisterHotKey・UnregisterHotKey と、押したキーの WM_HOTKEY。決まりは [`sake_user32_core::hotkey`]
//! (Windows 実機 guest/smallwin.golden)。
//!
//! ホットキーは前面かどうかによらず届く。WM_HOTKEY は登録したスレッドへ投函し、スレッドのホットキーは hwnd が NULL。

use kome::ThreadId;
use sake::end::End;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::{Env, Reply, WinError};
use sake_save::Save;
use sake_user32_core::hotkey::{Chord, Pressed, Taken, Unregistered};

use crate::cases::User32Case;
use crate::{Hwnd, Message, TickCount, User};

/// WM_HOTKEY。
pub(crate) const WM_HOTKEY: u32 = 0x0312;
/// MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN | MOD_NOREPEAT。
const KNOWN_MODIFIERS: u32 = 0x400F;

sake::word_args! {
    u32, std::convert::identity;
    /// ホットキーの番号。
    HotKeyId,
    /// MOD_* の印の組。
    Modifiers,
    /// 仮想キーコード。
    VirtualKey,
}

/// ホットキーの送り先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// ウィンドウ (スレッドのホットキーは無し)。
    #[save(1)]
    pub window: Option<Hwnd>,
    /// 登録したスレッド。
    #[save(2)]
    pub thread: ThreadId,
}

/// ホットキーの関数。
pub static APIS: [Api; 2] = [row!(User32, "RegisterHotKey", register_hot_key), row!(User32, "UnregisterHotKey", unregister_hot_key)];

/// 引数の `hwnd` の送り先。
///
/// # 契約
/// - 拒む: NULL でなく自分のスレッドのウィンドウでもなければ `End`
/// - 後: 呼んだスレッドと、NULL でなければそのウィンドウ @test(sake::guests smallwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn target(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<Target, End> {
    let thread = ctx.at().thread;
    if hwnd.0 == 0 {
        return Ok(Target { window: None, thread });
    }
    crate::input::api::own_window(ctx, api, hwnd.0)?;
    Ok(Target { window: Some(hwnd), thread })
}

/// RegisterHotKey。
///
/// # 契約
/// - 拒む: [`target`] の拒む形と、知らない修飾の印なら `End`
/// - 後: 登録して TRUE。同じキーの組の登録があれば ERROR_HOTKEY_ALREADY_REGISTERED で FALSE @test(sake::guests smallwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書けない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn register_hot_key(ctx: &mut Ctx<'_, '_, User>, (hwnd, id, modifiers, vk): (Hwnd, HotKeyId, Modifiers, VirtualKey)) -> Result<Reply, End> {
    const API: &str = "RegisterHotKey";
    let target = target(ctx, API, hwnd)?;
    let modifiers = modifiers.0;
    if modifiers & !KNOWN_MODIFIERS != 0 {
        return Err(unsupported(API, User32Case::OtherHotKey));
    }
    match ctx.dll_mut().desktop.hot_keys.register(target, id.0, Chord { modifiers, vk: vk.0 }) {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(Taken) => ctx.fail(WinError::HOTKEY_ALREADY_REGISTERED, FALSE),
    }
}

/// UnregisterHotKey。
///
/// # 契約
/// - 拒む: [`target`] の拒む形なら `End`
/// - 後: その送り先と番号の登録を全て消して TRUE。無ければ ERROR_HOTKEY_NOT_REGISTERED で FALSE @test(sake::guests smallwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書けない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn unregister_hot_key(ctx: &mut Ctx<'_, '_, User>, (hwnd, id): (Hwnd, HotKeyId)) -> Result<Reply, End> {
    let target = target(ctx, "UnregisterHotKey", hwnd)?;
    match ctx.dll_mut().desktop.hot_keys.unregister(target, id.0) {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(Unregistered) => ctx.fail(WinError::HOTKEY_NOT_REGISTERED, FALSE),
    }
}

/// 押したキーと修飾の組 `chord` がホットキーなら WM_HOTKEY を投函して真 (キーはウィンドウへ送らない)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 上の通り。押し続けで MOD_NOREPEAT なら何も投函せずに真 @test(sake::guests smallwin::the_default_host_matches_windows)
/// - 変える: user, env
/// - 失敗: 変えうる user, env — 投函の途中で止まる
///
/// 篩型で絞らない: キーはどの値でも (表を引くだけ)
pub(crate) fn pressed(user: &mut User, env: &mut Env<'_>, chord: Chord, repeated: bool) -> Result<bool, End> {
    let strike = match user.desktop.hot_keys.press(chord, repeated) {
        Pressed::Passed => return Ok(false),
        Pressed::Held => return Ok(true),
        Pressed::Struck(strike) => strike,
    };
    let time = TickCount::at(env.kernel.now());
    let pt = user.desktop.cursor;
    let hwnd = match strike.target.window {
        Some(window) => window.0,
        None => 0,
    };
    let message = Message { hwnd, message: WM_HOTKEY, wparam: strike.id, lparam: strike.lparam, time, pt };
    crate::msg::post(user, env, strike.target.thread, message)?;
    Ok(true)
}
