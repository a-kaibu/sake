//! 生の入力の登録と中身を尋ねる関数 (user32 の `RegisterRawInputDevices`・`GetRegisteredRawInputDevices`・`GetRawInputData`)。
//! 登録の受け方は [`crate::rawreg`]、中身の並びは [`crate::rawdata`]。
//!
//! Windows 実機 (808、guest/rawinput.golden の registered・guest/rawmsg.golden の input・header) で測った。
//! - 成功は最後のエラーを変えない。失敗した登録は何も変えない。
//! - WM_INPUT のハンドルは、取り除いてから次のメッセージを取り除くまで使える。使えないハンドルは ERROR_INVALID_HANDLE で、入れ物の
//!   ある問い合わせでは大きさに 8 (64 ビットの見出しとの差) を足す。足りない大きさは ERROR_INSUFFICIENT_BUFFER で、要る大きさに
//!   8 を足した値を書く。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::{ProcessId, ThreadId};
use sake_core::end::Case;
use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Handle, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;
use crate::inputcase::InputCase;
use crate::rawdata::Raw;
use crate::rawreg::{Asked, Registering, Registrations, registering};

/// RegisterRawInputDevices の状態。
pub struct Registry<'a> {
    /// プロセスごとの登録。
    pub registrations: &'a mut BTreeMap<ProcessId, Registrations>,
    /// ウィンドウと、その持ち主が呼んだプロセスか。
    pub owners: BTreeMap<Hwnd, bool>,
    /// 呼んだプロセス。
    pub process: ProcessId,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// GetRegisteredRawInputDevices の状態。
pub struct Registered<'a> {
    /// 呼んだプロセスの登録 (無ければ `None`)。
    pub registrations: Option<&'a Registrations>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// GetRawInputData の状態。
pub struct Data<'a> {
    /// スレッドごとの、取り出した中身のハンドルと中身。
    pub raws: &'a BTreeMap<ThreadId, (u32, Raw)>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 失敗の答え ((UINT)-1)。
const FAILED: u32 = 0xFFFF_FFFF;
/// RAWINPUTDEVICE の大きさ。
const DEVICE_LEN: u32 = 12;
/// 一度に受ける登録の数。
const MOST: u32 = 64;
/// 中身の全て (RID_INPUT)。
const RID_INPUT: u32 = 0x1000_0003;
/// 見出しだけ (RID_HEADER)。
const RID_HEADER: u32 = 0x1000_0005;
/// RAWINPUTHEADER の大きさ。
pub const HEADER_LEN: u32 = 16;
/// 64 ビットの Windows の見出しと、32 ビットの見出しの大きさの差。
const WIDER_HEADER: u32 = 8;

/// 中身の問い合わせの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sizing {
    /// 要る大きさ (入れ物が NULL)。
    Size(u32),
    /// 中身を書いて、その大きさを返す。
    Write(u32),
    /// 大きさを書き替えて失敗する。
    Short(u32),
    /// 使えないハンドル。大きさは書き替える値 (触れないなら `None`)。
    Invalid(Option<u32>),
}

/// ハンドルの中身の大きさ `needed` (使えないハンドルなら `None`) を、大きさ `room` の入れ物 (`buffer` があるか) へ求めた答え。
///
/// # 契約
/// - 後: 使えないハンドルは入れ物があれば大きさに 8 を足し、足りない大きさは要る大きさに 8 を足して失敗する。入れ物が無ければ要る大きさ @kani(raw_data_answers) @test(sake::guests rawmsg::the_default_host_matches_windows)
const fn data_answer(needed: Option<u32>, buffer: bool, room: u32) -> Sizing {
    match (needed, buffer) {
        (None, true) => Sizing::Invalid(Some(room.wrapping_add(WIDER_HEADER))),
        (None, false) => Sizing::Invalid(None),
        (Some(needed), false) => Sizing::Size(needed),
        (Some(needed), true) if room < needed => Sizing::Short(needed.wrapping_add(WIDER_HEADER)),
        (Some(needed), true) => Sizing::Write(needed),
    }
}

/// 語の並びのバイトの並び。
///
/// # 契約
/// - 後: 各語のリトルエンディアンの並び @test(sake::guests rawmsg::the_default_host_matches_windows)
fn bytes_of(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// `RegisterRawInputDevices`。
///
/// # Errors
///
/// 64 個を超える登録、読めない並び、別のプロセスの受け手、[`registering`] の拒むもの。
///
/// # 契約
/// - 後: 大きさか数の誤り・NULL・受けられない組は ERROR_INVALID_PARAMETER、知らない旗は ERROR_INVALID_FLAGS で FALSE (何も変えない)。他は順に置くか除いて TRUE @test(registrations_change_only_when_every_pair_is_taken) @test(sake::guests rawinput::the_default_host_matches_windows)
pub fn register_raw_input_devices(mut view: Registry<'_>, (devices, count, size): (Va, DataLength, DataLength)) -> Result<Answer, Halt> {
    if devices.get() == 0 || count.0 == 0 || size.0 != DEVICE_LEN {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    if count.0 > MOST {
        return Err(Halt::Refused(Case::from(InputCase::ManyRawDevices)));
    }
    let mut registrations = view.registrations.get(&view.process).cloned().absent_default(Absent::NotFound);
    for index in 0..count.0 {
        let at = devices.wrapping_add(index.wrapping_mul(DEVICE_LEN));
        let [device, flags, target] = refuse_fault(view.guest.words::<3>(at), InputCase::UnreadableRawDevices)?;
        let [page0, page1, usage0, usage1] = device.to_le_bytes();
        let (page, usage) = (u16::from_le_bytes([page0, page1]), u16::from_le_bytes([usage0, usage1]));
        let owned = view.owners.get(&Hwnd(target)).copied();
        if owned == Some(false) {
            return Err(Halt::Refused(Case::from(User32Case::OtherProcessWindow)));
        }
        match registering(Asked { page, usage, flags, target }, owned.is_some()).map_err(|case| Halt::Refused(Case::from(case)))? {
            Registering::Put(registration) => {
                registrations.0.insert((page, usage), registration);
                registrations.1.insert((page, usage));
            }
            Registering::Remove => {
                registrations.0.remove(&(page, usage));
                registrations.1.insert((page, usage));
            }
            Registering::BadFlags => return Ok(Answer::fail(WinError::INVALID_FLAGS, FALSE)),
            Registering::Refused => return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE)),
        }
    }
    view.registrations.insert(view.process, registrations);
    Ok(Answer::new(TRUE))
}

/// `GetRegisteredRawInputDevices`。
///
/// # Errors
///
/// 大きさの誤り・足りない数・読み書きできない入れ物。
///
/// # 契約
/// - 後: NULL の入れ物は登録の数を書いて 0。他は頁と使い道の順の登録を書いて、その数 @test(the_registrations_are_listed_in_order) @test(sake::guests rawinput::the_default_host_matches_windows)
pub fn get_registered_raw_input_devices(mut view: Registered<'_>, (list, count, size): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    if size.0 != DEVICE_LEN {
        return Err(Halt::Refused(Case::from(InputCase::RawDeviceSize)));
    }
    let mut words = Vec::new();
    let mut held = 0u32;
    if let Some(registrations) = view.registrations {
        for ((page, usage), registration) in &registrations.0 {
            words.extend([u32::from(*page) | u32::from(*usage) << 16, registration.flags, registration.target]);
            held = held.saturating_add(1);
        }
    }
    let [room] = refuse_fault(view.guest.words::<1>(count), User32Case::UnwritableOut)?;
    if list.get() == 0 {
        refuse_fault(view.guest.write(count, &held.to_le_bytes()), User32Case::UnwritableOut)?;
        return Ok(Answer::new(0));
    }
    if room < held {
        return Err(Halt::Refused(Case::from(InputCase::RawDeviceSize)));
    }
    refuse_fault(view.guest.write(list, &bytes_of(&words)), User32Case::UnwritableOut)?;
    Ok(Answer::new(held))
}

/// `GetRawInputData`。
///
/// # Errors
///
/// 読み書きできない大きさか入れ物、使えるハンドルへの RID_INPUT・RID_HEADER でない指示、別のスレッドの取り出した中身。
///
/// # 契約
/// - 後: 見出しの大きさの誤りは ERROR_INVALID_PARAMETER で -1。他は [`data_answer`] の答え (使えないハンドルは ERROR_INVALID_HANDLE、足りない大きさは ERROR_INSUFFICIENT_BUFFER で -1) @test(a_short_room_is_told_the_wider_size) @test(sake::guests rawmsg::the_default_host_matches_windows)
pub fn get_raw_input_data(mut view: Data<'_>, (handle, command, data, size, header): (Handle, Number, Va, Va, DataLength)) -> Result<Answer, Halt> {
    if header.0 != HEADER_LEN {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FAILED));
    }
    let mut found: Option<Raw> = None;
    for (owner, (given, raw)) in view.raws {
        if *given == handle.0 {
            if *owner != view.thread {
                return Err(Halt::Refused(Case::from(InputCase::OtherThreadsRawInput)));
            }
            found = Some(*raw);
        }
    }
    let [room] = refuse_fault(view.guest.words::<1>(size), User32Case::UnwritableOut)?;
    let needed = match (found, command.0) {
        (None, _) => None,
        (Some(raw), RID_INPUT) => Some(raw.size()),
        (Some(_), RID_HEADER) => Some(HEADER_LEN),
        (Some(_), _) => return Err(Halt::Refused(Case::from(InputCase::RawDataCommand))),
    };
    let (value, error) = match data_answer(needed, data.get() != 0, room) {
        Sizing::Size(needed) => {
            refuse_fault(view.guest.write(size, &needed.to_le_bytes()), User32Case::UnwritableOut)?;
            return Ok(Answer::new(0));
        }
        Sizing::Write(needed) => {
            let mut bytes = found.map(|raw| bytes_of(&raw.words())).absent_with(Absent::NotFound, Vec::new);
            bytes.truncate(sake_num::host_len(needed));
            refuse_fault(view.guest.write(data, &bytes), User32Case::UnwritableOut)?;
            return Ok(Answer::new(needed));
        }
        Sizing::Short(size) => (Some(size), WinError::INSUFFICIENT_BUFFER),
        Sizing::Invalid(size) => (size, WinError::INVALID_HANDLE),
    };
    if let Some(value) = value {
        refuse_fault(view.guest.write(size, &value.to_le_bytes()), User32Case::UnwritableOut)?;
    }
    Ok(Answer::fail(error, FAILED))
}
