//! 生の入力: 登録 (RegisterRawInputDevices) と、登録したプロセスへ届く WM_INPUT の中身 (RAWINPUT)。
//!
//! Windows 実機 (808、guest/rawmsg.golden) で測った規則:
//! - 登録したプロセスのウィンドウが前面なら、機器の出来事ごとに WM_INPUT が、同じ出来事の普通のメッセージの前に入る。受け手は登録の
//!   ウィンドウ、NULL ならフォーカスのウィンドウ。カーソルがウィンドウの外でも届く。旗 RIDEV_NOLEGACY なら普通のメッセージは入らない。
//! - メッセージの位置は動く前のカーソル。続く動きの WM_MOUSEMOVE は一つに重なるが、WM_INPUT は重ならない。
//! - SetCursorPos と、KEYEVENTF_UNICODE の文字は WM_INPUT にならない。SendInput の入力の機器のハンドルは 0。

use sake_user32_core::rawwords::{Bits, cleared, kept, serial_handle};
use sake_save::Save;
pub use sake_user32_core::rawdata::{Origin, Raw, button_flags, wheel_flags};
use sake_ordered::BTreeMap;

use super::queue_input;
use sake::end::End;

use sake::win::api::unsupported;
use crate::input::cases::InputCase;
use crate::{Hwnd, User};
use sake::win::{Env, state};

/// 汎用の機器の使い道の頁 (HID_USAGE_PAGE_GENERIC)。
pub(crate) const PAGE_GENERIC: u16 = 1;
/// マウスの使い道 (HID_USAGE_GENERIC_MOUSE)。
pub(crate) const USAGE_MOUSE: u16 = 2;
/// キーボードの使い道 (HID_USAGE_GENERIC_KEYBOARD)。
pub(crate) const USAGE_KEYBOARD: u16 = 6;

/// 登録を除く (RIDEV_REMOVE)。
const REMOVE: u32 = 0x0001;
/// 頁の全ての使い道 (RIDEV_PAGEONLY)。
const PAGE_ONLY: u32 = 0x0020;
/// 普通のメッセージを作らない (RIDEV_NOLEGACY。RIDEV_EXCLUDE と PAGE_ONLY の組)。
const NO_LEGACY: u32 = 0x0030;
/// 前面でなくても受ける (RIDEV_INPUTSINK)。
const SINK: u32 = 0x0100;
/// 機器の付け外しを知らせる (RIDEV_DEVNOTIFY)。登録には残らない。
const DEVICE_NOTIFY: u32 = 0x2000;
/// Windows が受ける旗の全て (RIDEV_EXCLUDE・RIDEV_CAPTUREMOUSE・RIDEV_APPKEYS・RIDEV_EXINPUTSINK を含む)。
const KNOWN: u32 = REMOVE | NO_LEGACY | SINK | 0x0200 | 0x0400 | 0x1000 | DEVICE_NOTIFY;

/// 登録一つ (RAWINPUTDEVICE の旗と受け手)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Registration {
    /// 旗 (RIDEV_*、RIDEV_DEVNOTIFY を除く)。
    #[save(1)]
    pub flags: u32,
    /// 受け手のウィンドウ (0 ならフォーカスのウィンドウ)。
    #[save(2)]
    pub target: u32,
}

/// RegisterRawInputDevices に渡された組一つの受け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registering {
    /// 登録を置く。
    Put(Registration),
    /// 登録を除く。
    Remove,
    /// 知らない旗 (ERROR_INVALID_FLAGS)。
    BadFlags,
    /// 受けられない組 (ERROR_INVALID_PARAMETER)。
    Refused,
}

/// 組 (頁 `page`、使い道 `usage`、旗 `flags`、受け手 `target`) の受け方。`exists` は受け手のウィンドウがあるか。
///
/// # 契約
/// - 拒む: RIDEV_EXCLUDE だけ・使い道のある RIDEV_PAGEONLY・RIDEV_CAPTUREMOUSE・RIDEV_APPKEYS・RIDEV_EXINPUTSINK と、マウスとキーボードの RIDEV_DEVNOTIFY (Windows で測っていない) は `UnmeasuredRawFlags`
/// - 後: 測った規則の受け方 @kani(raw_registration_rules) @test(sake::guests rawinput::the_default_host_matches_windows)
pub(crate) const fn registering(page: u16, usage: u16, flags: u32, target: u32, exists: bool) -> Result<Registering, InputCase> {
    if flags & !KNOWN != 0 {
        return Ok(Registering::BadFlags);
    }
    let kind = kept(flags, Bits(NO_LEGACY));
    if page == 0 || (usage == 0 && kind != PAGE_ONLY) || (target != 0 && !exists) {
        return Ok(Registering::Refused);
    }
    if flags & !(NO_LEGACY | REMOVE | SINK | DEVICE_NOTIFY) != 0 || (kind != 0 && kind != NO_LEGACY && (kind != PAGE_ONLY || usage != 0)) {
        return Err(InputCase::UnmeasuredRawFlags);
    }
    if flags & REMOVE != 0 {
        return Ok(if target == 0 { Registering::Remove } else { Registering::Refused });
    }
    let ordinary = page == PAGE_GENERIC && (usage == USAGE_MOUSE || usage == USAGE_KEYBOARD);
    if (flags & SINK != 0 && target == 0) || (kind == NO_LEGACY && !ordinary) {
        return Ok(Registering::Refused);
    }
    if ordinary && flags & DEVICE_NOTIFY != 0 {
        return Err(InputCase::UnmeasuredRawFlags);
    }
    Ok(Registering::Put(Registration { flags: cleared(flags, Bits(DEVICE_NOTIFY)), target }))
}

/// プロセスの登録 (頁と使い道の順)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Registrations(pub BTreeMap<(u16, u16), Registration>);

/// 機器の出来事の届け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Route {
    /// WM_INPUT の受け手 (0 ならフォーカスのウィンドウ)。
    pub(crate) target: u32,
    /// 普通のメッセージも作るか。
    pub(crate) legacy: bool,
}

impl Registrations {
    /// 頁 1 の使い道 `usage` の出来事の届け方。`front` は登録したプロセスのウィンドウが前面か。
    ///
    /// # 契約
    /// - 拒む: RIDEV_PAGEONLY の登録だけに当たる出来事と、前面でないときの RIDEV_INPUTSINK の登録の出来事 (Windows で測っていない)
    /// - 後: 登録が無いか前面でなければ `None`、他は登録の受け手と、RIDEV_NOLEGACY でないか @test(sake::guests rawmsg::the_default_host_matches_windows)
    pub(crate) fn route(&self, usage: u16, front: bool) -> Result<Option<Route>, InputCase> {
        let Some(found) = self.0.get(&(PAGE_GENERIC, usage)) else {
            return if self.0.contains_key(&(PAGE_GENERIC, 0)) { Err(InputCase::RawPageOnlyInput) } else { Ok(None) };
        };
        if front {
            Ok(Some(Route { target: found.target, legacy: found.flags & NO_LEGACY != NO_LEGACY }))
        } else if found.flags & SINK != 0 {
            Err(InputCase::RawSinkInBackground)
        } else {
            Ok(None)
        }
    }
}


/// RAWINPUTHEADER の大きさ。
pub(crate) const HEADER_LEN: u32 = 16;

/// WM_INPUT。
pub const WM_INPUT: u32 = 0x00FF;

/// 入力の通し番号 `serial` の生の入力のハンドル (WM_INPUT の lParam)。
///
/// # 契約
/// - 後: 0 でなく、2^31 個の続く番号の中で違うハンドル @kani(raw_handles)
pub(super) const fn handle(serial: u64) -> u32 {
    serial_handle(serial)
}

/// 使い道 `usage` の機器の出来事 `raw` を、登録したプロセスへ WM_INPUT で積む。普通のメッセージも作るかを答える。
///
/// # 契約
/// - 拒む: [`Registrations::route`] の拒むもの、前面のプロセスにフォーカスのウィンドウの無い NULL の受け手、列へ積む途中の失敗
/// - 後: 前面のウィンドウのプロセスが登録していれば、受け手 (NULL ならフォーカスのウィンドウ) の列に WM_INPUT がある (受け手がもう無ければ積まない)。登録が RIDEV_NOLEGACY なら偽、他は真 @test(sake::guests rawmsg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, &mut Env, u16, Raw) -> Result<bool, End>)]
pub(super) fn sent(user: &mut User, env: &mut Env<'_>, usage: u16, raw: Raw) -> Result<bool, End> {
    const API: &str = "WM_INPUT";
    let front = user.desktop.activation.foreground().and_then(|hwnd| user.window(hwnd.0)).map(|window| window.thread);
    let front = front.and_then(|thread| env.kernel.process_of(thread).ok().map(|process| (thread, process)));
    let mut found = None;
    for (process, registrations) in &user.raw_inputs {
        let active = front.filter(|(_, owner)| owner == process);
        if let Some(route) = registrations.route(usage, active.is_some()).map_err(|case| unsupported(API, case))? {
            found = active.map(|(thread, _)| (thread, route));
        }
    }
    let Some((thread, route)) = found else { return Ok(true) };
    let target = if route.target == 0 {
        let queue = user.queues.get(&thread).ok_or(state("前面のスレッドの列が無い"))?;
        queue.focus.hwnd().ok_or(unsupported(API, InputCase::RawWithoutFocus))?
    } else {
        Hwnd(route.target)
    };
    if user.window(target.0).is_some() {
        queue_input(user, env, target, (WM_INPUT, 0, 0), super::Kind::Raw(raw), raw.origin().extra())?;
    }
    Ok(route.legacy)
}


#[cfg(kani)]
mod proofs;
