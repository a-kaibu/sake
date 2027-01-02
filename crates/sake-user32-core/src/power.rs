//! RegisterPowerSettingNotification と UnregisterPowerSettingNotification (Windows 実機 guest/power.golden)。
//!
//! 電池もふたも無い、AC で動く、画面の点いた機械。登録すると今の値を持つ WM_POWERBROADCAST がウィンドウへ送られる。値の無い設定は何も送らない。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Handle, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Ptr};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::gesture::near;
use crate::windows::Windows;

sake_core::cases! {
    /// 電源の知らせの扱わない使い方。
    PowerCase {
        UnknownPowerSetting = "測っていない電源の設定の GUID (NULL を含む) の RegisterPowerSettingNotification",
        ServicePowerRecipient = "サービスか関数を受け手にする RegisterPowerSettingNotification (Windows で測っていない)",
        UnknownPowerHandle = "登録の無いハンドルの UnregisterPowerSettingNotification (Windows で測っていない)",
    }
}

/// 高いパフォーマンスの電源の計画の GUID (CI の Windows 実機)。
const HIGH_PERFORMANCE: [u8; 16] = [0xda, 0x7f, 0x5e, 0x8c, 0xbf, 0xe8, 0x96, 0x4a, 0x9a, 0x85, 0xa6, 0xe2, 0x3a, 0x8c, 0x63, 0x5c];

/// 返すハンドルの始め。ウィンドウや他の物の番号と重ならない。
const FIRST_HANDLE: u32 = 0x0A00_0004;

/// 測った電源の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Setting {
    /// AC か電池か。
    Acdc,
    /// 電池の残り。
    Battery,
    /// 画面の電源。
    Monitor,
    /// コンソールの画面の状態。
    ConsoleDisplay,
    /// 電源の計画。
    Personality,
    /// セッションの画面の状態。
    SessionDisplay,
    /// セッションの利用者の在席。
    SessionPresence,
    /// ふたの開閉。
    Lid,
    /// 退席の状態。
    Awaymode,
    /// 省電力の状態。
    PowerSaving,
    /// 利用者の在席。
    GlobalPresence,
}

/// 知らせる値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// DWORD。
    Word(u32),
    /// GUID。
    Guid([u8; 16]),
}

impl Setting {
    /// 全ての設定。
    pub const ALL: [Setting; 11] = [Setting::Acdc, Setting::Battery, Setting::Monitor, Setting::ConsoleDisplay, Setting::Personality, Setting::SessionDisplay, Setting::SessionPresence, Setting::Lid, Setting::Awaymode, Setting::PowerSaving, Setting::GlobalPresence];

    /// 設定の GUID のバイト列。
    ///
    /// # 契約
    /// - 後: 設定ごとに違う 16 バイト @test(every_setting_is_found_by_its_guid)
    #[must_use]
    pub const fn guid(self) -> [u8; 16] {
        match self {
            Setting::Acdc => [0x59, 0x9a, 0x3e, 0x5d, 0xd5, 0xe9, 0x00, 0x4b, 0xa6, 0xbd, 0xff, 0x34, 0xff, 0x51, 0x65, 0x48],
            Setting::Battery => [0x41, 0x80, 0xad, 0xa7, 0x5a, 0xb4, 0xae, 0x4c, 0x87, 0xa3, 0xee, 0xcb, 0xb4, 0x68, 0xa9, 0xe1],
            Setting::Monitor => [0x15, 0x10, 0x73, 0x02, 0x10, 0x45, 0x26, 0x45, 0x99, 0xe6, 0xe5, 0xa1, 0x7e, 0xbd, 0x1a, 0xea],
            Setting::ConsoleDisplay => [0x56, 0x95, 0xe6, 0x6f, 0x4a, 0x70, 0xa0, 0x47, 0x8f, 0x24, 0xc2, 0x8d, 0x93, 0x6f, 0xda, 0x47],
            Setting::Personality => [0x41, 0x85, 0x5d, 0x24, 0x43, 0x39, 0x22, 0x44, 0xb0, 0x25, 0x13, 0xa7, 0x84, 0xf6, 0x79, 0xb7],
            Setting::SessionDisplay => [0x0e, 0xc2, 0x84, 0x2b, 0x23, 0xad, 0xdf, 0x4d, 0x93, 0xdb, 0x05, 0xff, 0xbd, 0x7e, 0xfc, 0xa5],
            Setting::SessionPresence => [0x48, 0x45, 0x0f, 0x3c, 0x3f, 0xc0, 0x4d, 0x4c, 0xb9, 0xf2, 0x23, 0x7e, 0xde, 0x68, 0x63, 0x76],
            Setting::Lid => [0x4d, 0x0f, 0x3e, 0xba, 0x17, 0xb8, 0x94, 0x40, 0xa2, 0xd1, 0xd5, 0x63, 0x79, 0xe6, 0xa0, 0xf3],
            Setting::Awaymode => [0x80, 0xf5, 0xa7, 0x98, 0xf7, 0x01, 0xaa, 0x48, 0x9c, 0x0f, 0x44, 0x35, 0x2c, 0x29, 0xe5, 0xc0],
            Setting::PowerSaving => [0xc0, 0x58, 0x09, 0xe0, 0x13, 0xc2, 0xce, 0x4a, 0xac, 0x77, 0xfe, 0xcc, 0xed, 0x2e, 0xee, 0xa5],
            Setting::GlobalPresence => [0x1d, 0x8a, 0x6e, 0x78, 0x27, 0xb4, 0x44, 0x43, 0x92, 0x07, 0x09, 0xe7, 0x0b, 0xdc, 0xbe, 0xa9],
        }
    }

    /// GUID のバイト列の設定。
    ///
    /// # 契約
    /// - 後: [`Setting::guid`] がそのバイト列の設定、無ければ `None` @test(every_setting_is_found_by_its_guid)
    #[must_use]
    pub fn of(guid: [u8; 16]) -> Option<Setting> {
        Setting::ALL.into_iter().find(|setting| setting.guid() == guid)
    }

    /// 今の値。値を送らない設定は `None`。
    ///
    /// # 契約
    /// - 後: 電池・ふた・退席の設定だけが `None` @test(only_the_absent_hardware_is_silent)
    #[must_use]
    pub const fn value(self) -> Option<Data> {
        match self {
            Setting::Acdc | Setting::SessionPresence | Setting::PowerSaving | Setting::GlobalPresence => Some(Data::Word(0)),
            Setting::Monitor | Setting::ConsoleDisplay | Setting::SessionDisplay => Some(Data::Word(1)),
            Setting::Personality => Some(Data::Guid(HIGH_PERFORMANCE)),
            Setting::Battery | Setting::Lid | Setting::Awaymode => None,
        }
    }

    /// WM_POWERBROADCAST の lParam の POWERBROADCAST_SETTING。値を送らない設定は `None`。
    ///
    /// # 契約
    /// - 後: GUID、値のバイト数、値の順 @test(the_message_holds_the_guid_the_length_and_the_value)
    #[must_use]
    pub fn message(self) -> Option<Vec<u8>> {
        let data = match self.value()? {
            Data::Word(word) => word.to_le_bytes().to_vec(),
            Data::Guid(guid) => guid.to_vec(),
        };
        let length = u32::try_from(data.len()).ok()?;
        Some(self.guid().into_iter().chain(length.to_le_bytes()).chain(data).collect())
    }
}

/// 生きている登録と、次に返すハンドル。
#[derive(Clone, Debug, Default, Save)]
pub struct Registrations {
    held: BTreeMap<u32, ()>,
    made: u32,
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// 登録。
    pub registrations: &'a mut Registrations,
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// メモリ。
    pub guest: Guest<'a>,
    /// 知らせを送るウィンドウと設定。呼び出し側が送る。
    pub told: &'a mut Vec<(Hwnd, Setting)>,
}

fn refused(case: PowerCase) -> Halt {
    Halt::Refused(Case::from(case))
}

/// RegisterPowerSettingNotification(受け手, GUID の番地, 旗)。
///
/// # 契約
/// - 拒む: サービスか関数の旗 (1・2)、測っていない GUID
/// - 後: 旗が 0 でも 1・2 でもなければ ERROR_INVALID_PARAMETER の NULL。他は NULL でないハンドルを返し、受け手がウィンドウで値のある設定なら知らせを積む @test(a_registered_window_is_told_the_value)
pub fn register(mut view: View<'_>, (recipient, guid, flags): (Handle, Ptr, Number)) -> Result<Answer, Halt> {
    match flags.0 {
        0 => {}
        1 | 2 => return Err(refused(PowerCase::ServicePowerRecipient)),
        _ => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
    }
    if guid == Ptr::new(0) {
        return Err(refused(PowerCase::UnknownPowerSetting));
    }
    let setting = Setting::of(view.guest.read(near(guid)?)?).ok_or(refused(PowerCase::UnknownPowerSetting))?;
    let registrations = view.registrations;
    let handle = FIRST_HANDLE.wrapping_add(registrations.made.wrapping_mul(4));
    registrations.made = registrations.made.wrapping_add(1);
    registrations.held.insert(handle, ());
    let window = Hwnd(recipient.0);
    if view.windows.contains_key(&window) && setting.value().is_some() {
        view.told.push((window, setting));
    }
    Ok(Answer::fail(WinError::SUCCESS, handle))
}

/// UnregisterPowerSettingNotification(ハンドル)。
///
/// # 契約
/// - 拒む: NULL でない登録の無いハンドル
/// - 後: NULL は ERROR_INVALID_PARAMETER で FALSE。登録を外して TRUE @test(a_registration_is_removed_once)
pub fn unregister(registrations: &mut Registrations, (handle,): (Handle,)) -> Result<Answer, Halt> {
    if handle.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    registrations.held.remove(&handle.0).ok_or(refused(PowerCase::UnknownPowerHandle))?;
    Ok(Answer::new(TRUE))
}
