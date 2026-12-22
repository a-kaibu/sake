//! 生の入力: 登録 (RegisterRawInputDevices) と、登録したプロセスへ届く WM_INPUT の中身 (RAWINPUT)。
//!
//! Windows 実機 (808、guest/rawmsg.golden) で測った規則:
//! - 登録したプロセスのウィンドウが前面なら、機器の出来事ごとに WM_INPUT が、同じ出来事の普通のメッセージの前に入る。受け手は登録の
//!   ウィンドウ、NULL ならフォーカスのウィンドウ。カーソルがウィンドウの外でも届く。旗 RIDEV_NOLEGACY なら普通のメッセージは入らない。
//! - メッセージの位置は動く前のカーソル。続く動きの WM_MOUSEMOVE は一つに重なるが、WM_INPUT は重ならない。
//! - SetCursorPos と、KEYEVENTF_UNICODE の文字は WM_INPUT にならない。SendInput の入力の機器のハンドルは 0。

use std::collections::BTreeMap;

use super::queue_input;
use crate::end::End;

use crate::host::{Button, Scan, Vk};
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::user32::{Hwnd, User};
use crate::win::{Env, state};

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registration {
    /// 旗 (RIDEV_*、RIDEV_DEVNOTIFY を除く)。
    pub flags: u32,
    /// 受け手のウィンドウ (0 ならフォーカスのウィンドウ)。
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
///
/// 篩型で絞らない: 組の値はどの値でも (表と比べるだけ)
#[flux_rs::spec(fn(u16, u16, u32, u32, bool) -> Result<Registering, User32Case>)]
pub(crate) const fn registering(page: u16, usage: u16, flags: u32, target: u32, exists: bool) -> Result<Registering, User32Case> {
    if flags & !KNOWN != 0 {
        return Ok(Registering::BadFlags);
    }
    let kind = flags & NO_LEGACY;
    if page == 0 || (usage == 0 && kind != PAGE_ONLY) || (target != 0 && !exists) {
        return Ok(Registering::Refused);
    }
    if flags & !(NO_LEGACY | REMOVE | SINK | DEVICE_NOTIFY) != 0 || (kind != 0 && kind != NO_LEGACY && (kind != PAGE_ONLY || usage != 0)) {
        return Err(User32Case::UnmeasuredRawFlags);
    }
    if flags & REMOVE != 0 {
        return Ok(if target == 0 { Registering::Remove } else { Registering::Refused });
    }
    let ordinary = page == PAGE_GENERIC && (usage == USAGE_MOUSE || usage == USAGE_KEYBOARD);
    if (flags & SINK != 0 && target == 0) || (kind == NO_LEGACY && !ordinary) {
        return Ok(Registering::Refused);
    }
    if ordinary && flags & DEVICE_NOTIFY != 0 {
        return Err(User32Case::UnmeasuredRawFlags);
    }
    Ok(Registering::Put(Registration { flags: flags & !DEVICE_NOTIFY, target }))
}

/// プロセスの登録 (頁と使い道の順)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
    ///
    /// 篩型で絞らない: 使い道はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16, bool) -> Result<Option<Route>, User32Case>)]
    pub(crate) fn route(&self, usage: u16, front: bool) -> Result<Option<Route>, User32Case> {
        let Some(found) = self.0.get(&(PAGE_GENERIC, usage)) else {
            return if self.0.contains_key(&(PAGE_GENERIC, 0)) { Err(User32Case::RawPageOnlyInput) } else { Ok(None) };
        };
        if front {
            Ok(Some(Route { target: found.target, legacy: found.flags & NO_LEGACY != NO_LEGACY }))
        } else if found.flags & SINK != 0 {
            Err(User32Case::RawSinkInBackground)
        } else {
            Ok(None)
        }
    }
}

/// 出来事を出したもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// ホストの機器。
    Device,
    /// SendInput。値は dwExtraInfo。
    Sent(u32),
}

impl Origin {
    /// メッセージの付け足しの値 (GetMessageExtraInfo)。
    ///
    /// # 契約
    /// - 後: SendInput なら渡された値、機器なら 0 @kani(raw_data_layout)
    ///
    /// 篩型で絞らない: 付け足しの値はどの値でも (選ぶだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn extra(self) -> u32 {
        match self {
            Origin::Device => 0,
            Origin::Sent(extra) => extra,
        }
    }

    /// RAWINPUTHEADER の機器のハンドル。
    ///
    /// # 契約
    /// - 後: SendInput なら 0、機器なら `device` @kani(raw_data_layout)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    const fn device(self, device: u32) -> u32 {
        match self {
            Origin::Device => device,
            Origin::Sent(_) => 0,
        }
    }
}

/// sake の機械のマウスの、生の入力の機器のハンドル。
pub(crate) const MOUSE_DEVICE: u32 = 0x0001_0043;
/// sake の機械のキーボードの、生の入力の機器のハンドル。
pub(crate) const KEYBOARD_DEVICE: u32 = 0x0001_0041;
/// RIM_TYPEMOUSE。
pub(crate) const TYPE_MOUSE: u32 = 0;
/// RIM_TYPEKEYBOARD。
pub(crate) const TYPE_KEYBOARD: u32 = 1;

/// RAWINPUTHEADER の大きさ。
pub(crate) const HEADER_LEN: u32 = 16;

/// WM_INPUT。
pub const WM_INPUT: u32 = 0x00FF;

/// 入力の通し番号 `serial` の生の入力のハンドル (WM_INPUT の lParam)。
///
/// # 契約
/// - 後: 0 でなく、2^31 個の続く番号の中で違うハンドル @kani(raw_handles)
///
/// 篩型で絞らない: 番号はどの値でも (下のビットを取るだけ)
#[flux_rs::spec(fn(u64) -> u32)]
pub(super) const fn handle(serial: u64) -> u32 {
    let [a, b, c, d, ..] = serial.to_le_bytes();
    u32::from_le_bytes([a, b, c, d]) << 1 | 1
}

/// 使い道 `usage` の機器の出来事 `raw` を、登録したプロセスへ WM_INPUT で積む。普通のメッセージも作るかを答える。
///
/// # 契約
/// - 拒む: [`Registrations::route`] の拒むもの、前面のプロセスにフォーカスのウィンドウの無い NULL の受け手、列へ積む途中の失敗
/// - 後: 前面のウィンドウのプロセスが登録していれば、受け手 (NULL ならフォーカスのウィンドウ) の列に WM_INPUT がある (受け手がもう無ければ積まない)。登録が RIDEV_NOLEGACY なら偽、他は真 @test(sake::guests rawmsg::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 積む途中で止まる
///
/// 篩型で絞らない: 使い道はどの値でも (表を引くだけ)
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
        queue.focus.ok_or(unsupported(API, User32Case::RawWithoutFocus))?
    } else {
        Hwnd(route.target)
    };
    if user.window(target.0).is_some() {
        queue_input(user, env, target, (WM_INPUT, 0, 0), super::Kind::Raw(raw), raw.origin().extra())?;
    }
    Ok(route.legacy)
}

/// WM_INPUT の中身一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raw {
    /// マウス (RAWMOUSE)。
    Mouse {
        /// 出したもの。
        origin: Origin,
        /// usButtonFlags (下の 16 ビット) と usButtonData (上の 16 ビット)。
        buttons: u32,
        /// 横の動き。
        dx: i32,
        /// 縦の動き。
        dy: i32,
    },
    /// キーボード (RAWKEYBOARD)。
    Key {
        /// 出したもの。
        origin: Origin,
        /// 仮想キー。
        vk: Vk,
        /// 走査コード。
        scan: Scan,
        /// 押したか。
        down: bool,
    },
}

/// ホイールの usButtonFlags (RI_MOUSE_WHEEL)。
const WHEEL: u32 = 0x0400;
/// 離したキーの Flags (RI_KEY_BREAK)。
const BREAK: u32 = 1;
/// 拡張キーの Flags (RI_KEY_E0)。
const EXTENDED: u32 = 2;

/// ボタンの usButtonFlags (RI_MOUSE_*_DOWN・RI_MOUSE_*_UP)。
///
/// # 契約
/// - 後: 左・右・中の順に 1・4・16、離したらその倍 @kani(raw_data_layout) @test(sake::guests rawmsg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗の値はボタンごとに決まる (証明は raw_data_layout)
#[flux_rs::spec(fn(Button, bool) -> u32)]
pub(crate) const fn button_flags(button: Button, down: bool) -> u32 {
    let base = match button {
        Button::Left => 0x01,
        Button::Right => 0x04,
        Button::Middle => 0x10,
    };
    if down { base } else { base << 1 }
}

/// ホイールの usButtonFlags と、上の 16 ビットの量。
///
/// # 契約
/// - 後: 下の 16 ビットは RI_MOUSE_WHEEL、上は量 @kani(raw_data_layout) @test(sake::guests rawmsg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 量はどの値でも (並べるだけ)
#[flux_rs::spec(fn(i16) -> u32)]
pub(crate) fn wheel_flags(delta: i16) -> u32 {
    u32::from(delta.cast_unsigned()) << 16 | WHEEL
}

impl Raw {
    /// 出したもの。
    ///
    /// # 契約
    /// - 後: 作ったときの出したもの @kani(raw_data_layout)
    #[flux_rs::spec(fn(Self) -> Origin)]
    const fn origin(self) -> Origin {
        match self {
            Raw::Mouse { origin, .. } | Raw::Key { origin, .. } => origin,
        }
    }

    /// RAWINPUT の語。
    ///
    /// # 契約
    /// - 後: RAWINPUTHEADER (種類・大きさ・機器・0) の後に、マウスは RAWMOUSE の 6 語、キーは RAWKEYBOARD の 4 語 (走査コードと旗、仮想キー、WM_KEYDOWN か WM_KEYUP、付け足しの値)。使わない語は 0 @kani(raw_data_layout) @test(sake::guests rawmsg::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> [u32; _])]
    pub(crate) fn words(self) -> [u32; 10] {
        match self {
            Raw::Mouse { origin, buttons, dx, dy } => {
                [TYPE_MOUSE, self.len(), origin.device(MOUSE_DEVICE), 0, 0, buttons, 0, dx.cast_unsigned(), dy.cast_unsigned(), origin.extra()]
            }
            Raw::Key { origin, vk, scan, down } => {
                let flags = if down { 0 } else { BREAK } | if scan.extended { EXTENDED } else { 0 };
                let message = if down { super::WM_KEYDOWN } else { super::WM_KEYUP };
                [TYPE_KEYBOARD, self.len(), origin.device(KEYBOARD_DEVICE), 0, u32::from(scan.code) | flags << 16, u32::from(vk.0) << 16, message, origin.extra(), 0, 0]
            }
        }
    }

    /// RAWINPUT の大きさ (dwSize)。
    ///
    /// # 契約
    /// - 後: マウスは 40、キーは 32 @kani(raw_data_layout) @test(sake::guests rawmsg::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 40 || v == 32})]
    pub(crate) const fn len(self) -> u32 {
        match self {
            Raw::Mouse { .. } => 40,
            Raw::Key { .. } => 32,
        }
    }
}

#[cfg(kani)]
mod proofs;
