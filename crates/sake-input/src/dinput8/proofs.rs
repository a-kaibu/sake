//! DirectInput の装置の規則・引数の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use super::create::{Enumeration, enumeration, version_failure};
use super::device::{Acquired, Device, Front, Level, LevelAnswer, Standing, level};
use super::ids::{DeviceGuid, device_of, wanted_face};
use super::keyboard::{Header, header, is_key};
use super::layout::{Axis, Layout, Place};
use super::mouse::{Single, is_mouse, is_part, is_single, late, single, state};
use super::object::{Edition, Face, Gear, Kind};
use sake::win::args::Hwnd;
use sake::win::user32::Travel;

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
                    (Standing::Acquired { since }, Some(layout)) if size == layout.len() => Ok((layout, since)),
                    (Standing::Acquired { .. }, _) => Err(0x8007_0057),
                };
                assert_eq!(device.readable(front, size), expected);
            }
        }
    }
}

/// 頭の六つの語とオブジェクトの三つの語の全ての値: 受けるのは `c_dfDIKeyboard` の形だけ。
#[kani::proof]
#[kani::unwind(1)]
fn dinput_keyboard_format() {
    let words: [u32; 6] = kani::any();
    let [size, object_size, flags, data_size, count, objects] = words;
    let expected = if size != 24 || data_size & 3 != 0 {
        Header::Invalid
    } else if (object_size, flags, data_size, count) == (16, 2, 256, 256) {
        Header::Keyboard(objects)
    } else {
        Header::Unmeasured
    };
    assert_eq!(header(words), expected);
    let index: u8 = kani::any();
    let object: [u32; 3] = kani::any();
    let [low, middle, high, top] = object[1].to_le_bytes();
    let button = (low, middle, high, top) == (0x0C, index, 0, 0x80);
    assert_eq!(is_key(index, object), object[0] == u32::from(index) && button && object[2] == 0);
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

/// 種類と旗の全ての値: 装置が無いと答えるのは、測ったつながったゲームコントローラーだけ。
#[kani::proof]
#[kani::unwind(1)]
fn dinput_enumeration() {
    let [kind, flags]: [u32; 2] = kani::any();
    let answer = enumeration(kind, flags);
    assert_eq!(answer == Enumeration::Nothing, (kind, flags) == (4, 1));
    assert_eq!(answer == Enumeration::Invalid, kind == 4 && flags | 0x0007_0101 != 0x0007_0101);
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
        DeviceGuid::Keyboard
    } else if value == known(0x602B_1D6F) {
        DeviceGuid::Mouse
    } else if [0x702B_1D6F, 0x802B_1D6F, 0x812B_1D6F, 0x822B_1D6F, 0x832B_1D6F].into_iter().any(|first| value == known(first)) {
        DeviceGuid::OtherSystem
    } else {
        DeviceGuid::Unknown
    };
    assert_eq!(device_of(wanted), expected);
}

/// 頭の六つの語・オブジェクトの GUID と三つの語の全ての値: 受けるのは `c_dfDIMouse` の形だけ。GUID の参照は一つの 128 ビットの値で書く。
#[kani::proof]
#[kani::unwind(17)]
fn dinput_mouse_format() {
    let words: [u32; 6] = kani::any();
    let [size, object_size, flags, data_size, count, _] = words;
    assert_eq!(is_mouse(words), (size, object_size, flags, data_size, count) == (24, 16, 2, 16, 7));
    let index: u32 = kani::any();
    let guid: Option<[u8; 16]> = kani::any();
    let object: [u32; 3] = kani::any();
    let [offset, kind, zero] = object;
    let place = match index {
        0..=2 => offset == index * 4 && guid.map(u128::from_be_bytes) == Some(0xE002_6DA3_F3C9_CF11_BFC7_4445_5354_0000 + (u128::from(index) << 120)),
        3..=6 => offset == index + 9 && guid.is_none(),
        _ => false,
    };
    let expected_kind = match index {
        0 | 1 => 0x00FF_FF03,
        2 => 0x80FF_FF03,
        3 | 4 => 0x00FF_FF0C,
        _ => 0x80FF_FF0C,
    };
    assert_eq!(is_part(index, guid, object), place && kind == expected_kind && zero == 0);
}

/// 動きとボタンの全ての値: 状態は三つの軸の語と、左・右・中と 0 の四つのバイト。参照は一つの 128 ビットの値で書く。
#[kani::proof]
#[kani::unwind(4)]
fn dinput_mouse_state() {
    let moved = Travel { x: kani::any(), y: kani::any(), wheel: kani::any() };
    let buttons: [u8; 3] = kani::any();
    let axis = |value: i32| u128::from(u32::from_le_bytes(value.to_le_bytes()));
    let [left, right, middle] = buttons.map(u128::from);
    let expected = axis(moved.x) | axis(moved.y) << 32 | axis(moved.wheel) << 64 | left << 96 | right << 104 | middle << 112;
    assert_eq!(u128::from_le_bytes(state(moved, buttons)), expected);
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

/// 一つだけのオブジェクトの形式の、データの大きさ・GUID・三つの語の全ての値: 据わるのはデータに収まる軸か、無くてもよいキーだけで、
/// 軸の量は形の大きさの最後の 4 バイトに置かれる。
#[kani::proof]
#[kani::unwind(17)]
fn dinput_single_axis() {
    let words: [u32; 6] = kani::any();
    let [size, object_size, flags, _, count, _] = words;
    assert_eq!(is_single(words), (size, object_size, flags, count) == (24, 16, 2, 1));
    let data_size: u32 = kani::any();
    let guid: Option<[u8; 16]> = kani::any();
    let object: [u32; 3] = kani::any();
    let [offset, kind, _] = object;
    let number = guid.map(|guid| u128::from_be_bytes(guid).wrapping_sub(0xE002_6DA3_F3C9_CF11_BFC7_4445_5354_0000));
    let moved = Travel { x: kani::any(), y: kani::any(), wheel: kani::any() };
    match single(data_size, guid, object) {
        Single::Set(layout) => {
            assert!(offset + 4 == data_size && layout.len() == data_size && object[2] == 0);
            match layout {
                Layout::Axis(axis, place) => {
                    let (which, amount) = match axis {
                        Axis::X => (0, moved.x),
                        Axis::Y => (1, moved.y),
                        Axis::Wheel => (2, moved.wheel),
                    };
                    assert!(number == Some(which << 120) && kind & 0x7FFF_FFFF == 0x00FF_FF03);
                    assert_eq!(axis.of(moved), amount);
                    assert_eq!(place == Place::Late, data_size == 8);
                    assert_eq!(u64::from_le_bytes(late(amount)), u64::from(u32::from_le_bytes(amount.to_le_bytes())) << 32);
                }
                Layout::Nothing => assert!(kind == 0x80FF_FF0C),
                Layout::Keyboard | Layout::Mouse => panic!("一つの軸の形式でない"),
            }
        }
        Single::Invalid => assert!(u64::from(offset) + 4 > u64::from(data_size) || kind == 0x00FF_FF0C),
        Single::Unmeasured => {}
    }
}
