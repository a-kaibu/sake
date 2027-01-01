//! 生の入力の登録 (RegisterRawInputDevices の組) の受け方と届け方。Windows 実機 (808、guest/rawinput.golden・rawmsg.golden) で測った。

#[cfg(kani)]
mod proofs;

use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;

use crate::inputcase::InputCase;
use crate::rawwords::{Bits, cleared, kept};

/// 汎用の機器の使い道の頁 (HID_USAGE_PAGE_GENERIC)。
pub const PAGE_GENERIC: u16 = 1;
/// マウスの使い道 (HID_USAGE_GENERIC_MOUSE)。
pub const USAGE_MOUSE: u16 = 2;
/// キーボードの使い道 (HID_USAGE_GENERIC_KEYBOARD)。
pub const USAGE_KEYBOARD: u16 = 6;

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

/// RAWINPUTDEVICE の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 使い道の頁。
    pub page: u16,
    /// 使い道。
    pub usage: u16,
    /// 旗。
    pub flags: u32,
    /// 受け手のウィンドウ。
    pub target: u32,
}

/// 組 `asked` の受け方。`exists` は受け手のウィンドウがあるか。
///
/// # 契約
/// - 拒む: RIDEV_EXCLUDE だけ・使い道のある RIDEV_PAGEONLY・RIDEV_CAPTUREMOUSE・RIDEV_APPKEYS・RIDEV_EXINPUTSINK と、マウスとキーボードの RIDEV_DEVNOTIFY (Windows で測っていない) は `UnmeasuredRawFlags`
/// - 後: 測った規則の受け方 @kani(raw_registration_rules) @test(sake::guests rawinput::the_default_host_matches_windows)
pub const fn registering(asked: Asked, exists: bool) -> Result<Registering, InputCase> {
    let Asked { page, usage, flags, target } = asked;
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

/// プロセスの登録 (頁と使い道の順) と、[`Registrations::forget`] の後にアプリが登録か取り消しをした使い道。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Registrations(pub BTreeMap<(u16, u16), Registration>, pub BTreeSet<(u16, u16)>);

/// 機器の出来事の届け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    /// WM_INPUT の受け手 (0 ならフォーカスのウィンドウ)。
    pub target: u32,
    /// 普通のメッセージも作るか。
    pub legacy: bool,
}

impl Registrations {
    /// 頁 1 の使い道 `usage` の登録と、アプリが触った印を無くす (DirectInput の排他の取得とその解放)。
    ///
    /// # 契約
    /// - 後: `usage` の登録も印も無い @test(sake::guests dinputexcl::the_default_host_matches_windows)
    pub fn forget(&mut self, usage: u16) {
        self.0.remove(&(PAGE_GENERIC, usage));
        self.1.remove(&(PAGE_GENERIC, usage));
    }

    /// 頁 1 の使い道 `usage` の出来事の届け方。`front` は登録したプロセスのウィンドウが前面か。
    ///
    /// # 契約
    /// - 拒む: RIDEV_PAGEONLY の登録だけに当たる出来事と、前面でないときの RIDEV_INPUTSINK の登録の出来事 (Windows で測っていない)
    /// - 後: 登録が無いか前面でなければ `None`、他は登録の受け手と、RIDEV_NOLEGACY でないか @test(sake::guests rawmsg::the_default_host_matches_windows)
    pub fn route(&self, usage: u16, front: bool) -> Result<Option<Route>, InputCase> {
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
