//! 生の入力の関数 (user32 の `GetRawInputDeviceList`・`RegisterRawInputDevices`・`GetRegisteredRawInputDevices`・
//! `GetRawInputData`)。登録の規則と中身の並びは [`super::input::raw`]。
//!
//! Windows 実機 (808、guest/rawinput.golden の list.*・raw.*・registered・data.*、guest/rawmsg.golden の input・header) で測った。
//! - 成功は最後のエラーを変えない。失敗した登録は何も変えない。
//! - WM_INPUT のハンドルは、取り除いてから次のメッセージを取り除くまで使える。使えないハンドルは ERROR_INVALID_HANDLE で、入れ物の
//!   ある問い合わせでは大きさに 8 (64 ビットの見出しとの差) を足す。足りない大きさは ERROR_INSUFFICIENT_BUFFER で、要る大きさに
//!   8 を足した値を書く。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{DataLength, Number};
use crate::input::cases::InputCase;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::{Side, WinError};
use sake::win::handles::Handle as KernelHandle;
use crate::input::raw::{HEADER_LEN, KEYBOARD_DEVICE, MOUSE_DEVICE, Raw, Registering, TYPE_KEYBOARD, TYPE_MOUSE, registering};
use crate::{Hwnd, User};

/// 生の入力の関数。
pub static APIS: [Api; 4] = [
    row!(User32, "GetRawInputDeviceList", get_raw_input_device_list),
    row!(User32, "RegisterRawInputDevices", register_raw_input_devices),
    row!(User32, "GetRegisteredRawInputDevices", get_registered_raw_input_devices),
    row!(User32, "GetRawInputData", get_raw_input_data),
];

/// 失敗の答え ((UINT)-1)。
const FAILED: u32 = 0xFFFF_FFFF;
/// RAWINPUTDEVICELIST の大きさ。
const LISTED_LEN: u32 = 8;
/// RAWINPUTDEVICE の大きさ。
const DEVICE_LEN: u32 = 12;
/// sake の機械の機器 (ハンドルと種類)。マウスとキーボードが一つずつ。
const DEVICES: [[u32; 2]; 2] = [[MOUSE_DEVICE, TYPE_MOUSE], [KEYBOARD_DEVICE, TYPE_KEYBOARD]];
/// 一度に受ける登録の数。
const MOST: u32 = 64;
/// 中身の全て (RID_INPUT)。
const RID_INPUT: u32 = 0x1000_0003;
/// 見出しだけ (RID_HEADER)。
const RID_HEADER: u32 = 0x1000_0005;
/// 64 ビットの Windows の見出しと、32 ビットの見出しの大きさの差。
const WIDER_HEADER: u32 = 8;

/// 語の並びのバイトの並び。
///
/// # 契約
/// - 後: 各語のリトルエンディアンの並び @test(sake::guests rawmsg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
fn bytes_of(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// # 契約
/// - 拒む: 読み書きできない入れ物 (Windows で測っていない) は `End`
/// - 後: 大きさの誤りは ERROR_INVALID_PARAMETER、NULL の数は ERROR_NOACCESS、足りない数は機器の数を書いて ERROR_INSUFFICIENT_BUFFER で -1。NULL の入れ物は機器の数を書いて 0。他は [`DEVICES`] を書いて機器の数 @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_raw_input_device_list(ctx: &mut Ctx<'_, '_, User>, (list, count, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetRawInputDeviceList";
    const HELD: u32 = 2;
    const { assert!(DEVICES.len() == 2) };
    if size.0 != LISTED_LEN {
        return ctx.fail(WinError::INVALID_PARAMETER, FAILED);
    }
    let room = match abi::read_value::<u32>(ctx.process(), ctx.env(), count).or_fault()? {
        Ok(room) => room,
        Err(fault) => return ctx.fail(WinError::of_buffer(fault, Side::Caught), FAILED),
    };
    if list.get() == 0 || room < HELD {
        abi::write_u32(ctx.process(), ctx.env(), count, HELD).or_unsupported(API, User32Case::UnwritableOut)?;
        return if list.get() == 0 { Ok(Reply::Return(0)) } else { ctx.fail(WinError::INSUFFICIENT_BUFFER, FAILED) };
    }
    abi::write_bytes(ctx.process(), ctx.env(), list, &bytes_of(DEVICES.as_flattened())).or_unsupported(API, User32Case::UnwritableOut)?;
    Ok(Reply::Return(HELD))
}

/// # 契約
/// - 拒む: 64 個を超える登録、読めない並び、別のプロセスの受け手、[`registering`] の拒むものは `End`
/// - 後: 大きさか数の誤り・NULL・受けられない組は ERROR_INVALID_PARAMETER、知らない旗は ERROR_INVALID_FLAGS で FALSE (何も変えない)。他は順に置くか除いて TRUE @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, DataLength, DataLength)) -> Result<Reply, End>)]
fn register_raw_input_devices(ctx: &mut Ctx<'_, '_, User>, (devices, count, size): (Va, DataLength, DataLength)) -> Result<Reply, End> {
    const API: &str = "RegisterRawInputDevices";
    if devices.get() == 0 || count.0 == 0 || size.0 != DEVICE_LEN {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if count.0 > MOST {
        return Err(unsupported(API, InputCase::ManyRawDevices));
    }
    let process = ctx.process();
    let mut registrations = ctx.dll().raw_inputs.get(&process).cloned().absent_default(Absent::NotFound);
    for index in 0..count.0 {
        let at = devices.wrapping_add(index.wrapping_mul(DEVICE_LEN));
        let [device, flags, target] = abi::read_value::<[u32; 3]>(process, ctx.env(), at).or_unsupported(API, InputCase::UnreadableRawDevices)?;
        let [page0, page1, usage0, usage1] = device.to_le_bytes();
        let (page, usage) = (u16::from_le_bytes([page0, page1]), u16::from_le_bytes([usage0, usage1]));
        let owner = ctx.dll().windows.get(&Hwnd(target)).map(|window| window.thread).and_then(|thread| ctx.env().kernel.process_of(thread).ok());
        if owner.is_some_and(|owner| owner != process) {
            return Err(unsupported(API, User32Case::OtherProcessWindow));
        }
        match registering(page, usage, flags, target, owner.is_some()).map_err(|case| unsupported(API, case))? {
            Registering::Put(registration) => drop(registrations.0.insert((page, usage), registration)),
            Registering::Remove => drop(registrations.0.remove(&(page, usage))),
            Registering::BadFlags => return ctx.fail(WinError::INVALID_FLAGS, FALSE),
            Registering::Refused => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        }
    }
    ctx.dll_mut().raw_inputs.insert(process, registrations);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 大きさの誤り・足りない数・読み書きできない入れ物 (Windows で測っていない) は `End`
/// - 後: NULL の入れ物は登録の数を書いて 0。他は頁と使い道の順の登録を書いて、その数 @test(sake::guests rawinput::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_registered_raw_input_devices(ctx: &mut Ctx<'_, '_, User>, (list, count, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetRegisteredRawInputDevices";
    if size.0 != DEVICE_LEN {
        return Err(unsupported(API, InputCase::RawDeviceSize));
    }
    let process = ctx.process();
    let mut words = Vec::new();
    let mut held = 0u32;
    if let Some(registrations) = ctx.dll().raw_inputs.get(&process) {
        for ((page, usage), registration) in &registrations.0 {
            words.extend([u32::from(*page) | u32::from(*usage) << 16, registration.flags, registration.target]);
            held = held.saturating_add(1);
        }
    }
    let room = abi::read_value::<u32>(process, ctx.env(), count).or_unsupported(API, User32Case::UnwritableOut)?;
    if list.get() == 0 {
        abi::write_u32(process, ctx.env(), count, held).or_unsupported(API, User32Case::UnwritableOut)?;
        return Ok(Reply::Return(0));
    }
    if room < held {
        return Err(unsupported(API, InputCase::RawDeviceSize));
    }
    abi::write_bytes(process, ctx.env(), list, &bytes_of(&words)).or_unsupported(API, User32Case::UnwritableOut)?;
    Ok(Reply::Return(held))
}

/// 中身の問い合わせの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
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
///
/// 篩型で絞らない: 大きさはどの値でも (溢れは 2^32 で回る)
const fn data_answer(needed: Option<u32>, buffer: bool, room: u32) -> Answer {
    match (needed, buffer) {
        (None, true) => Answer::Invalid(Some(room.wrapping_add(WIDER_HEADER))),
        (None, false) => Answer::Invalid(None),
        (Some(needed), false) => Answer::Size(needed),
        (Some(needed), true) if room < needed => Answer::Short(needed.wrapping_add(WIDER_HEADER)),
        (Some(needed), true) => Answer::Write(needed),
    }
}

/// # 契約
/// - 拒む: 読み書きできない大きさか入れ物、使えるハンドルへの RID_INPUT・RID_HEADER でない指示、別のスレッドの取り出した中身 (Windows で測っていない) は `End`
/// - 後: 見出しの大きさの誤りは ERROR_INVALID_PARAMETER で -1。他は [`data_answer`] の答え (使えないハンドルは ERROR_INVALID_HANDLE、足りない大きさは ERROR_INSUFFICIENT_BUFFER で -1) @test(sake::guests rawmsg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (KernelHandle, Number, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_raw_input_data(ctx: &mut Ctx<'_, '_, User>, (handle, command, data, size, header): (KernelHandle, Number, Va, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetRawInputData";
    if header.0 != HEADER_LEN {
        return ctx.fail(WinError::INVALID_PARAMETER, FAILED);
    }
    let thread = ctx.thread();
    let mut found: Option<Raw> = None;
    for (owner, (given, raw)) in &ctx.dll().raws {
        if *given == handle.0 {
            if *owner != thread {
                return Err(unsupported(API, InputCase::OtherThreadsRawInput));
            }
            found = Some(*raw);
        }
    }
    let room = abi::read_value::<u32>(ctx.process(), ctx.env(), size).or_unsupported(API, User32Case::UnwritableOut)?;
    let needed = match (found, command.0) {
        (None, _) => None,
        (Some(raw), RID_INPUT) => Some(raw.len()),
        (Some(_), RID_HEADER) => Some(HEADER_LEN),
        (Some(_), _) => return Err(unsupported(API, InputCase::RawDataCommand)),
    };
    let resize = match data_answer(needed, data.get() != 0, room) {
        Answer::Size(needed) => {
            abi::write_u32(ctx.process(), ctx.env(), size, needed).or_unsupported(API, User32Case::UnwritableOut)?;
            return Ok(Reply::Return(0));
        }
        Answer::Write(needed) => {
            let mut bytes = found.map(|raw| bytes_of(&raw.words())).absent_with(Absent::NotFound, Vec::new);
            bytes.truncate(sake::guest::host_len(needed));
            abi::write_bytes(ctx.process(), ctx.env(), data, &bytes).or_unsupported(API, User32Case::UnwritableOut)?;
            return Ok(Reply::Return(needed));
        }
        Answer::Short(size) => (Some(size), WinError::INSUFFICIENT_BUFFER),
        Answer::Invalid(size) => (size, WinError::INVALID_HANDLE),
    };
    let (value, error) = resize;
    if let Some(value) = value {
        abi::write_u32(ctx.process(), ctx.env(), size, value).or_unsupported(API, User32Case::UnwritableOut)?;
    }
    ctx.fail(error, FAILED)
}

#[cfg(kani)]
mod proofs;
