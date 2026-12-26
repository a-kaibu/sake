//! DirectInput の装置の規則・引数の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use super::create::version_failure;
use sake_input_core::dinput::objects::{Filter, filter};
use sake_input_core::dinput::guids::Instance;
use super::device::{Acquired, Device, Front, Level, LevelAnswer, Standing, level};
use super::ids::{DeviceGuid, device_of, wanted_face};
use sake_input_core::dinput::layout::{Axis, Layout, Place};
use super::object::{Edition, Face, Gear, Kind};
use sake::win::args::Hwnd;
use sake_user32::Travel;

/// 旗の全ての値: 排他と前面のそれぞれちょうど一つと DISCL_NOWINKEY の有無だけの組の他は失敗で、据わるのは非排他の三つの組だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dinput_cooperative_level() {
    let hwnd = Hwnd(kani::any());
    let flags: u32 = kani::any();
    let answer = level(hwnd, flags);
    let expected = match (flags, hwnd.0) {
        (0xA, _) => LevelAnswer::Set(Level::Background),
        (0x1A, _) => LevelAnswer::Fail(0x8000_4001),
        (0x5 | 0x6 | 0x9 | 0x15 | 0x16 | 0x19, 0) => LevelAnswer::Fail(0x8007_0006),
        (0x6 | 0x16, _) => LevelAnswer::Set(Level::Foreground(hwnd)),
        (0x9 | 0x19, _) => LevelAnswer::Fail(0x8000_4001),
        (0x5 | 0x15, _) => LevelAnswer::Unmeasured,
        _ => LevelAnswer::Fail(0x8007_0057),
    };
    assert_eq!(answer, expected);
}

/// 任意の前面。
fn any_front() -> Front {
    Front { hwnd: kani::any::<bool>().then(|| Hwnd(kani::any())), losses: kani::any() }
}

/// 任意の状態の形。
fn any_layout() -> Layout {
    let axis = match kani::any::<u8>() { 0 => Axis::X, 1 => Axis::Y, _ => Axis::Wheel };
    match kani::any::<u8>() {
        0 => Layout::Keyboard,
        1 => Layout::Mouse,
        2 => Layout::Axis(axis, Place::Whole),
        3 => Layout::Axis(axis, Place::Late),
        _ => Layout::Nothing,
    }
}

/// 任意の操作を四つ続けても、装置は「形式・レベル・取得」の参照の模型と同じ答えを返す。
#[kani::proof]
#[kani::unwind(5)]
fn dinput_device_steps() {
    let mut device = Device::NEW;
    let mut format: Option<Layout> = None;
    let mut level = Level::Unset;
    // 取得したときの数と、前面に結び付いていればそのときの回数。
    let mut held: Option<(u64, Option<u32>)> = None;
    for _ in 0..4 {
        let front = any_front();
        let lost = matches!(held, Some((_, Some(losses))) if front.losses != Some(losses));
        let alive = held.is_some() && !lost;
        let standing = match held {
            None => Standing::Idle,
            Some(_) if lost => Standing::Lost,
            Some((since, _)) => Standing::Acquired { since },
        };
        assert_eq!(device.standing(front), standing);
        let classic: bool = kani::any();
        let edition = if classic { Edition::Classic } else { Edition::Eight };
        let polled = match standing {
            Standing::Idle => 0x8007_000C,
            Standing::Lost => 0x8007_001E,
            Standing::Acquired { .. } => u32::from(!classic),
        };
        assert_eq!(device.poll(front, edition), polled);
        assert_eq!(device.window(), if let Level::Foreground(hwnd) = level { Some(hwnd) } else { None });
        match kani::any::<u8>() {
            0 => {
                let layout = any_layout();
                assert_eq!(device.set_format(front, layout), if alive { 0x8007_00AA } else { 0 });
                if !alive {
                    format = Some(layout);
                }
            }
            1 => {
                let wanted = match kani::any::<u8>() {
                    0 => Level::Unset,
                    1 => Level::Background,
                    _ => Level::Foreground(Hwnd(kani::any())),
                };
                assert_eq!(device.set_level(front, wanted), if alive { 0x8007_00AA } else { 0 });
                if !alive {
                    level = wanted;
                }
            }
            2 => {
                let keys: u64 = kani::any();
                let bound = matches!(level, Level::Foreground(_));
                let behind = matches!(level, Level::Foreground(hwnd) if front.hwnd != Some(hwnd) || front.losses.is_none());
                let (result, foreground) = if format.is_none() {
                    (0x8007_0057, false)
                } else if alive {
                    (1, false)
                } else if behind {
                    held = None;
                    (0x8007_0005, false)
                } else {
                    held = Some((keys, if bound { front.losses } else { None }));
                    (0, bound)
                };
                assert_eq!(device.acquire(front, keys), Acquired { result, foreground });
            }
            3 => {
                assert_eq!(device.unacquire(front), u32::from(!alive));
                held = None;
            }
            _ => {
                let size: u32 = kani::any();
                let expected = match (standing, format) {
                    (Standing::Idle, _) => Err(0x8007_000C),
                    (Standing::Lost, _) => Err(0x8007_001E),
                    (Standing::Acquired { since }, Some(layout)) if size == layout.size() => Ok((layout, since)),
                    (Standing::Acquired { .. }, _) => Err(0x8007_0057),
                };
                assert_eq!(device.readable(front, size), expected);
            }
        }
    }
}

/// 任意の世代と版: 成功は dinput8.dll の 0x0800 と dinput.dll の測った四つだけで、他の失敗は最も新しい版との大小で決まる。
#[kani::proof]
#[kani::unwind(1)]
fn dinput_version() {
    let version: u32 = kani::any();
    let (edition, newest) = if kani::any() { (Edition::Eight, 0x0800) } else { (Edition::Classic, 0x0700) };
    let known = match edition {
        Edition::Eight => version == 0x0800,
        Edition::Classic => version == 0x0300 || version == 0x0500 || version == 0x050A || version == 0x05B2 || version == 0x0602 || version == 0x061A || version == 0x0700,
    };
    let expected = if known {
        None
    } else if version == 0 {
        Some(0x8007_0015)
    } else if version < newest {
        Some(0x8007_0481)
    } else {
        Some(0x8007_047E)
    };
    assert_eq!(version_failure(edition, version), expected);
}

/// EnumObjects の旗の全ての値: 使えない旗があるときだけ DIERR_INVALIDPARAM、種類の欄は 0x5F の中。
#[kani::proof]
fn dinput_object_filter() {
    let flags: u32 = kani::any();
    let answer = filter(flags);
    assert_eq!(answer == Filter::Invalid, flags & 0x8000_0020 != 0);
    if let Filter::Kinds(kinds) = answer {
        assert_eq!(kinds, flags & 0x5F);
    }
}

/// `value` が三つの IID のどれかか。
fn one_of(value: u128, known: [u128; 3]) -> bool {
    let [a, b, c] = known;
    value == a || value == b || value == c
}

/// GUID の全ての値と四つの種類: 面を持つ照会は、種類ごとの A・W (dinput.dll は三つの版ずつ) と IUnknown だけ。参照は一つの 128 ビットの値で書く。
#[kani::proof]
#[kani::unwind(17)]
fn dinput_wanted_faces() {
    let iid: [u8; 16] = kani::any();
    let value = u128::from_be_bytes(iid);
    let gear = if kani::any() { Gear::Keyboard } else { Gear::Mouse(Travel::default()) };
    let (kind, ansi, wide) = match kani::any::<u8>() {
        0 => (
            Kind::Input(Edition::Eight),
            [0x3080_79BF_3A48_A24D_AA99_5D64_ED36_9700; 3],
            [0x3180_79BF_3A48_A24D_AA99_5D64_ED36_9700; 3],
        ),
        1 => (
            Kind::Device(Edition::Eight, gear, Device::NEW),
            [0x8010_D454_15DC_3348_A41B_748F_73A3_8179; 3],
            [0x8110_D454_15DC_3348_A41B_748F_73A3_8179; 3],
        ),
        2 => (
            Kind::Input(Edition::Classic),
            [0x6013_5289_8AAA_CF11_BFC7_4445_5354_0000, 0x62E6_4459_8AAA_CF11_BFC7_4445_5354_0000, 0x84B6_4C9A_6D23_D311_8E9D_00C0_4F68_44AE],
            [0x6113_5289_8AAA_CF11_BFC7_4445_5354_0000, 0x63E6_4459_8AAA_CF11_BFC7_4445_5354_0000, 0x85B6_4C9A_6D23_D311_8E9D_00C0_4F68_44AE],
        ),
        _ => (
            Kind::Device(Edition::Classic, gear, Device::NEW),
            [0x80E6_4459_2EC9_CF11_BFC7_4445_5354_0000, 0x82E6_4459_2EC9_CF11_BFC7_4445_5354_0000, 0xBCC6_D757_5623_D311_8E9D_00C0_4F68_44AE],
            [0x81E6_4459_2EC9_CF11_BFC7_4445_5354_0000, 0x83E6_4459_2EC9_CF11_BFC7_4445_5354_0000, 0xBDC6_D757_5623_D311_8E9D_00C0_4F68_44AE],
        ),
    };
    let expected = if one_of(value, ansi) {
        Some(Face::Ansi)
    } else if one_of(value, wide) {
        Some(Face::Wide)
    } else if value == 0xC000_0000_0000_0046 {
        Some(Face::Unknown)
    } else {
        None
    };
    assert_eq!(wanted_face(kind, iid), expected);
}

/// GUID の全ての値: 装置は最初の語だけが違う決まった GUID で、キーボードとマウスはその一つずつ。
#[kani::proof]
#[kani::unwind(17)]
fn dinput_device_guids() {
    let wanted: [u8; 16] = kani::any();
    let value = u128::from_be_bytes(wanted);
    let known = |first: u128| (first << 96) | 0xA0D5_CF11_BFC7_4445_5354_0000;
    let expected = if value == known(0x612B_1D6F) {
        DeviceGuid::Keyboard(Instance::System)
    } else if value == known(0x822B_1D6F) {
        DeviceGuid::Keyboard(Instance::Emulated)
    } else if value == known(0x832B_1D6F) {
        DeviceGuid::Keyboard(Instance::Emulated2)
    } else if value == known(0x602B_1D6F) {
        DeviceGuid::Mouse(Instance::System)
    } else if value == known(0x802B_1D6F) {
        DeviceGuid::Mouse(Instance::Emulated)
    } else if value == known(0x812B_1D6F) {
        DeviceGuid::Mouse(Instance::Emulated2)
    } else if value == known(0x702B_1D6F) {
        DeviceGuid::OtherSystem
    } else {
        DeviceGuid::Unknown
    };
    assert_eq!(device_of(wanted), expected);
}

/// 二つの DLL・取得の前の様子・答えの全ての組: ERROR_INVALID_HANDLE にするのは dinput.dll だけで、解放と、他の装置があるか
/// 前面に結び付かない取得。
#[kani::proof]
#[kani::unwind(1)]
fn dinput_last_errors() {
    use super::device::{Before, error_after_acquire, error_after_unacquire};
    use sake::win::error::WinError;
    let (classic, before_any, foreground): (bool, bool, bool) = kani::any();
    let result: u32 = kani::any();
    let before = if classic { Before::Classic { others: before_any } } else { Before::Eight { first: before_any } };
    let expected = if classic {
        Some(if foreground && !before_any { WinError::SUCCESS } else { WinError::INVALID_HANDLE })
    } else if foreground || before_any {
        Some(WinError::SUCCESS)
    } else {
        None
    };
    assert_eq!(error_after_acquire(before, foreground), expected);
    let edition = if classic { Edition::Classic } else { Edition::Eight };
    let released = error_after_unacquire(edition, result);
    assert_eq!(released, if classic && result == 0 { Some(WinError::INVALID_HANDLE) } else { None });
}
