//! DirectInput の装置の規則・引数の規則。ゲストの読み書きとオブジェクトの表は範囲外。

use super::create::{Enumeration, enumeration, version_failure};
use super::device::{Acquired, Device, Front, Level, LevelAnswer, Standing, level};
use super::ids::{DeviceGuid, device_of, wanted_face};
use super::keyboard::{Header, header, is_key};
use super::object::{Face, Kind};
use crate::win::user32::Hwnd;

/// 旗の全ての値: 測った旗だけの組は、排他と前面のそれぞれちょうど一つのときだけ据わり、他は失敗。
#[kani::proof]
#[kani::unwind(1)]
fn dinput_cooperative_level() {
    let hwnd = Hwnd(kani::any());
    let flags: u32 = kani::any();
    let answer = level(hwnd, flags);
    if flags >= 0x10 {
        assert_eq!(answer, LevelAnswer::Unmeasured);
        return;
    }
    let expected = match flags {
        0x5 => LevelAnswer::Unmeasured,
        0x6 if hwnd.0 != 0 => LevelAnswer::Set(Level::Foreground(hwnd)),
        0x6 => LevelAnswer::Fail(0x8007_0006),
        0x9 => LevelAnswer::Fail(0x8000_4001),
        0xA => LevelAnswer::Set(Level::Background),
        _ => LevelAnswer::Fail(0x8007_0057),
    };
    assert_eq!(answer, expected);
}

/// 任意の前面。
fn any_front() -> Front {
    Front { hwnd: kani::any::<bool>().then(|| Hwnd(kani::any())), losses: kani::any() }
}

/// 任意の操作を四つ続けても、装置は「形式・レベル・取得」の参照の模型と同じ答えを返す。
#[kani::proof]
#[kani::unwind(5)]
fn dinput_device_steps() {
    let mut device = Device::NEW;
    let mut format = false;
    let mut level = Level::Unset;
    // 取得したときの数と、前面に結び付いていればそのときの回数。
    let mut held: Option<(u64, Option<u64>)> = None;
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
                assert_eq!(device.set_format(front), if alive { 0x8007_00AA } else { 0 });
                format |= !alive;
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
                let first: bool = kani::any();
                let bound = matches!(level, Level::Foreground(_));
                let behind = matches!(level, Level::Foreground(hwnd) if front.hwnd != Some(hwnd) || front.losses.is_none());
                let (result, clears_error) = if !format {
                    (0x8007_0057, false)
                } else if alive {
                    (1, false)
                } else if behind {
                    held = None;
                    (0x8007_0005, false)
                } else {
                    held = Some((keys, if bound { front.losses } else { None }));
                    (0, bound || first)
                };
                assert_eq!(device.acquire(front, keys, first), Acquired { result, clears_error });
            }
            3 => {
                assert_eq!(device.unacquire(front), u32::from(!alive));
                held = None;
            }
            _ => {
                let [size, len]: [u32; 2] = kani::any();
                let expected = match standing {
                    Standing::Idle => Err(0x8007_000C),
                    Standing::Lost => Err(0x8007_001E),
                    Standing::Acquired { since } => if size == len { Ok(since) } else { Err(0x8007_0057) },
                };
                assert_eq!(device.readable(front, size, len), expected);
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

/// 版の全ての値: 成功は 0x0800 だけで、他の失敗は版の大小で決まる。
#[kani::proof]
#[kani::unwind(1)]
fn dinput_version() {
    let version: u32 = kani::any();
    let expected = if version == 0 {
        Some(0x8007_0015)
    } else if version < 0x0800 {
        Some(0x8007_0481)
    } else if version > 0x0800 {
        Some(0x8007_047E)
    } else {
        None
    };
    assert_eq!(version_failure(version), expected);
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

/// GUID の全ての値: 面を持つ照会は、種類ごとの A・W と IUnknown の三つだけ。参照は一つの 128 ビットの値で書く。
#[kani::proof]
#[kani::unwind(17)]
fn dinput_wanted_faces() {
    let iid: [u8; 16] = kani::any();
    let value = u128::from_be_bytes(iid);
    let (kind, ansi, wide) = if kani::any() {
        (Kind::Input, 0x3080_79BF_3A48_A24D_AA99_5D64_ED36_9700, 0x3180_79BF_3A48_A24D_AA99_5D64_ED36_9700)
    } else {
        (Kind::Keyboard(Device::NEW), 0x8010_D454_15DC_3348_A41B_748F_73A3_8179, 0x8110_D454_15DC_3348_A41B_748F_73A3_8179)
    };
    let expected = if value == ansi {
        Some(Face::Ansi)
    } else if value == wide {
        Some(Face::Wide)
    } else if value == 0xC000_0000_0000_0046 {
        Some(Face::Unknown)
    } else {
        None
    };
    assert_eq!(wanted_face(kind, iid), expected);
}

/// GUID の全ての値: 装置は最初の語だけが違う決まった GUID で、キーボードはその一つ。
#[kani::proof]
#[kani::unwind(17)]
fn dinput_device_guids() {
    let wanted: [u8; 16] = kani::any();
    let value = u128::from_be_bytes(wanted);
    let known = |first: u128| (first << 96) | 0xA0D5_CF11_BFC7_4445_5354_0000;
    let expected = if value == known(0x612B_1D6F) {
        DeviceGuid::Keyboard
    } else if [0x602B_1D6F, 0x702B_1D6F, 0x802B_1D6F, 0x812B_1D6F, 0x822B_1D6F, 0x832B_1D6F].into_iter().any(|first| value == known(first)) {
        DeviceGuid::OtherSystem
    } else {
        DeviceGuid::Unknown
    };
    assert_eq!(device_of(wanted), expected);
}
