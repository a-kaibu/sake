//! 装置とオブジェクトのプロパティ (GetProperty・SetProperty) の答え。
//!
//! Windows 実機の値は guest/dinputdata.golden と guest/dinputproperty.golden。

use super::custom::Kind;
use super::edition::Api;
use super::layout::Axis;
use super::objects::KEYBOARD;
use super::queue::{Shape, Source};

/// 引数の誤り (E_INVALIDARG)。
pub const DIERR_INVALIDPARAM: u32 = 0x8007_0057;
/// 指したオブジェクトが無い (ERROR_FILE_NOT_FOUND の HRESULT)。
pub const DIERR_OBJECTNOTFOUND: u32 = 0x8007_0002;
/// そのプロパティは指せない (E_NOTIMPL)。
pub const DIERR_UNSUPPORTED: u32 = 0x8000_4001;
/// 読むだけのプロパティ (E_ACCESSDENIED)。
pub const DIERR_READONLY: u32 = 0x8007_0005;
/// DIPROPHEADER の大きさ。
const HEADER_SIZE: u32 = 16;
/// DIPH_DEVICE・DIPH_BYOFFSET・DIPH_BYID・DIPH_BYUSAGE。
const BY_DEVICE: u32 = 0;
const BY_OFFSET: u32 = 1;
const BY_ID: u32 = 2;
const BY_USAGE: u32 = 3;
/// マウスの軸とボタンの数 (GetCapabilities と同じ)。
const MOUSE_AXES: u32 = 3;
const MOUSE_BUTTONS: u32 = 5;
/// DIDFT_RELAXIS と DIDFT_PSHBUTTON。
const AXIS_TYPE: u32 = 0x01;
const BUTTON_TYPE: u32 = 0x04;

/// DIPROP_BUFFERSIZE。
const BUFFERSIZE: u32 = 1;
/// DIPROP_AXISMODE。
const AXISMODE: u32 = 2;
/// DIPROP_GRANULARITY。
const GRANULARITY: u32 = 3;
/// DIPROP_RANGE。
const RANGE: u32 = 4;
/// DIPROP_FFGAIN。
const GAIN: u32 = 7;
/// DIPROP_KEYNAME。
const KEYNAME: u32 = 20;
/// DIPROP_APPDATA。
const APPDATA: u32 = 22;
/// DIPROP_SCANCODE。
const SCANCODE: u32 = 23;
/// DIPROP_USERNAME。
const USERNAME: u32 = 25;
/// これより大きい番号は測っていない。
const LAST: u32 = 26;

/// DIPROPHEADER の後ろの三つの語と dwSize。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// dwSize。
    pub size: u32,
    /// dwHeaderSize。
    pub header_size: u32,
    /// dwObj。
    pub object: u32,
    /// dwHow。
    pub how: u32,
}

/// GetProperty の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 失敗の値。
    Fail(u32),
    /// 緩衝の大きさ (dwData)。
    Buffer,
    /// 軸の形式 (dwData)。
    AxisMode,
    /// 力の強さ (dwData)。
    Gain,
    /// 空の利用者の名前を書いて S_FALSE。
    UserName,
    /// 軸の刻み (dwData)。
    Granularity(u32),
    /// 相対の軸の範囲 (最小と最大)。
    Range,
    /// 形式の `.0` の位置のオブジェクトの応用の値 (dwData)。
    AppData(u32),
    /// キーの名前 (260 文字の欄を 0 で埋めて書く)。
    KeyName(&'static str),
    /// 走査符号 (dwData)。
    Scancode(u32),
    /// Windows で測っていない。
    Unmeasured,
}

/// SetProperty の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// 失敗の値。
    Fail(u32),
    /// 緩衝の大きさを据える。
    Buffer,
    /// 軸の形式を据える。
    AxisMode,
    /// 何も変えずに DI_OK (死角と飽和はマウスとキーボードに効かない)。
    Accept,
    /// 力の強さを据える。
    Gain,
    /// 較正の有無 (0 か 1)。
    Calibration,
    /// 形式の `.0` の位置のオブジェクトの応用の値を据える。
    AppData(u32),
    /// Windows で測っていない。
    Unmeasured,
}

/// 引数の指す相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Device,
    Object(Source),
    Usage,
}

/// id (DIDFT_* | 番号 << 8) のオブジェクト。
fn by_id(gear: Kind, id: u32) -> Option<Source> {
    let (kind, instance) = (id & 0xFF, id >> 8);
    let instance = u8::try_from(instance).ok()?;
    match gear {
        Kind::Mouse if kind == AXIS_TYPE => [Axis::X, Axis::Y, Axis::Wheel].get(usize::from(instance)).map(|&axis| Source::Axis(axis)),
        Kind::Mouse => (kind == BUTTON_TYPE && (MOUSE_AXES..MOUSE_AXES + MOUSE_BUTTONS).contains(&u32::from(instance))).then(|| Source::Button(instance.wrapping_sub(3))),
        Kind::Keyboard => (kind == BUTTON_TYPE && KEYBOARD.iter().any(|key| key.dik == instance)).then_some(Source::Key(instance)),
    }
}

/// 据えた形式 `shape` の `offset` にあるオブジェクト (形式を据えていなければ無い)。
fn by_offset(gear: Kind, shape: Option<Shape>, offset: u32) -> Option<Source> {
    let shape = shape?;
    let found = |source: &Source| shape.offset(*source) == Some(offset);
    match gear {
        Kind::Mouse => [Source::Axis(Axis::X), Source::Axis(Axis::Y), Source::Axis(Axis::Wheel)].into_iter().chain((0..5).map(Source::Button)).find(found),
        Kind::Keyboard => KEYBOARD.iter().map(|key| Source::Key(key.dik)).find(found),
    }
}

/// 指す相手。指せなければ返す値 (測っていない dwHow は `None`)。
fn target(gear: Kind, shape: Option<Shape>, header: Header) -> Result<Target, Option<u32>> {
    if header.header_size != HEADER_SIZE {
        return Err(Some(DIERR_INVALIDPARAM));
    }
    match header.how {
        BY_DEVICE if header.object != 0 => Err(Some(DIERR_INVALIDPARAM)),
        BY_DEVICE => Ok(Target::Device),
        BY_OFFSET => by_offset(gear, shape, header.object).map(Target::Object).ok_or(Some(DIERR_OBJECTNOTFOUND)),
        BY_ID => by_id(gear, header.object).map(Target::Object).ok_or(Some(DIERR_OBJECTNOTFOUND)),
        BY_USAGE => Ok(Target::Usage),
        _ => Err(None),
    }
}

/// プロパティ `id` の構造体の大きさ (合わないと DIERR_INVALIDPARAM)。`None` はどの大きさでも合わない。
const fn size_of(id: u32) -> Option<u32> {
    match id {
        11 | 21 => None,
        4 | 18 | 19 => Some(24),
        12 => Some(552),
        13 | 14 | 16 | KEYNAME | USERNAME | 26 => Some(536),
        _ => Some(20),
    }
}

/// 番号・指す相手・大きさを確かめた相手。失敗は返す値か測っていないこと。
fn checked(gear: Kind, shape: Option<Shape>, id: u32, header: Header) -> Result<Target, Option<u32>> {
    if id == 0 || id > LAST {
        return Err(None);
    }
    let target = target(gear, shape, header)?;
    // DIPROP_AUTOCENTER の隣の 17 番は大きさを見ない。
    if id != 17 && size_of(id) != Some(header.size) {
        return Err(Some(DIERR_INVALIDPARAM));
    }
    if target == Target::Usage && !matches!(id, BUFFERSIZE | AXISMODE) {
        return Err(None);
    }
    Ok(target)
}

/// キーの名前。
fn name(dik: u8) -> Option<&'static str> {
    KEYBOARD.iter().find(|key| key.dik == dik)?.name
}

/// 応用の値を覚える場所 (据えた形式の中の位置)。形式に無ければ DIERR_OBJECTNOTFOUND、形式を据える前に番号で指すのは測っていない。
fn app_slot(shape: Option<Shape>, how: u32, source: Source) -> Result<u32, Option<u32>> {
    match shape {
        None if how == BY_ID => Err(None),
        None => Err(Some(DIERR_OBJECTNOTFOUND)),
        Some(shape) => match shape.offset(source) {
            Some(offset) => Ok(offset),
            None => Err(Some(DIERR_OBJECTNOTFOUND)),
        },
    }
}

/// オブジェクトのプロパティ。
fn object_get(shape: Option<Shape>, id: u32, how: u32, source: Source) -> Answer {
    match (id, source) {
        (GRANULARITY, Source::Axis(Axis::Wheel)) => Answer::Granularity(120),
        (GRANULARITY, Source::Axis(_)) => Answer::Granularity(1),
        (RANGE, Source::Axis(_)) => Answer::Range,
        (KEYNAME, Source::Key(dik)) => match name(dik) {
            Some(name) => Answer::KeyName(name),
            None => Answer::Unmeasured,
        },
        (SCANCODE, Source::Key(dik)) => Answer::Scancode(u32::from(dik)),
        (APPDATA, _) => match app_slot(shape, how, source) {
            Ok(offset) => Answer::AppData(offset),
            Err(Some(result)) => Answer::Fail(result),
            Err(None) => Answer::Unmeasured,
        },
        _ => Answer::Fail(DIERR_UNSUPPORTED),
    }
}

/// dinput.dll の装置が dinput8.dll と違う GetProperty の答え (同じなら `None`)。dinput8 で足されたプロパティ (キーの名前・
/// 応用の値・走査符号・利用者の名前) は指せない。測っていない番号は `Unmeasured`。
const fn classic_get(id: u32, target: Target) -> Option<Answer> {
    match (id, target) {
        (BUFFERSIZE | AXISMODE | GRANULARITY | RANGE | GAIN, _) => None,
        (KEYNAME | APPDATA | SCANCODE, Target::Object(_)) | (USERNAME, Target::Device) => Some(Answer::Fail(DIERR_UNSUPPORTED)),
        _ => Some(Answer::Unmeasured),
    }
}

/// GetProperty の答え。
///
/// # 契約
/// - 後: dwHeaderSize が 16 でない、DIPH_DEVICE で dwObj が 0 でない、大きさがプロパティと合わなければ DIERR_INVALIDPARAM。指すオブジェクトが無ければ DIERR_OBJECTNOTFOUND。装置は緩衝・軸の形式・力の強さ・利用者の名前、オブジェクトは刻み・範囲・名前・走査符号・応用の値を答え、他は E_NOTIMPL @test(sake::guests dinputproperty::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[must_use]
pub fn get(api: Api, gear: Kind, shape: Option<Shape>, id: u32, header: Header) -> Answer {
    let target = match checked(gear, shape, id, header) {
        Ok(target) => target,
        Err(Some(result)) => return Answer::Fail(result),
        Err(None) => return Answer::Unmeasured,
    };
    if api == Api::Classic
        && let Some(answer) = classic_get(id, target)
    {
        return answer;
    }
    match target {
        Target::Device => match id {
            BUFFERSIZE => Answer::Buffer,
            AXISMODE => Answer::AxisMode,
            GAIN => Answer::Gain,
            USERNAME => Answer::UserName,
            KEYNAME | SCANCODE => Answer::Fail(DIERR_INVALIDPARAM),
            _ => Answer::Fail(DIERR_UNSUPPORTED),
        },
        Target::Object(source) => object_get(shape, id, header.how, source),
        Target::Usage => Answer::Fail(DIERR_UNSUPPORTED),
    }
}

/// SetProperty の答え。
///
/// # 契約
/// - 後: 引数の誤りは [`get`] と同じ。読むだけのプロパティは E_ACCESSDENIED。装置の緩衝・軸の形式・力の強さは据え、死角と飽和は何もせず、他は E_NOTIMPL。オブジェクトの応用の値は形式の中のオブジェクトに据え、形式に無ければ DIERR_OBJECTNOTFOUND @test(sake::guests dinputproperty::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[must_use]
pub fn set(api: Api, gear: Kind, shape: Option<Shape>, id: u32, header: Header) -> Change {
    let target = match checked(gear, shape, id, header) {
        Ok(target) => target,
        Err(Some(result)) => return Change::Fail(result),
        Err(None) => return Change::Unmeasured,
    };
    if api == Api::Classic {
        match id {
            APPDATA => return Change::Fail(DIERR_UNSUPPORTED),
            BUFFERSIZE | AXISMODE | GRANULARITY | RANGE | 5 | GAIN => {}
            _ => return Change::Unmeasured,
        }
    }
    if matches!(id, GRANULARITY | 8 | 12 | 16 | 24 | USERNAME | 26) {
        return Change::Fail(DIERR_READONLY);
    }
    match (target, id) {
        (Target::Device, BUFFERSIZE) => Change::Buffer,
        (Target::Device, AXISMODE) => Change::AxisMode,
        (Target::Device, 5 | 6 | 10) => Change::Accept,
        (Target::Device, GAIN) => Change::Gain,
        (Target::Device, 9) => Change::Calibration,
        (Target::Device, KEYNAME | SCANCODE) => Change::Fail(DIERR_INVALIDPARAM),
        (Target::Object(source), APPDATA) => match app_slot(shape, header.how, source) {
            Ok(offset) => Change::AppData(offset),
            Err(Some(result)) => Change::Fail(result),
            Err(None) => Change::Unmeasured,
        },
        _ => Change::Fail(DIERR_UNSUPPORTED),
    }
}

#[cfg(test)]
mod tests {
    use super::Api;
    use proptest::prelude::*;

    use super::{Answer, Change, Header, get, set};
    use crate::dinput::custom::Kind;
    use crate::dinput::layout::Layout;
    use crate::dinput::queue::Shape;

    proptest! {
        /// 装置の緩衝の大きさと答えるのは、DIPH_DEVICE の正しい大きさの引数だけ。
        #[test]
        fn only_the_device_passes(size in 0_u32..32, header_size in 0_u32..32, object in any::<u32>(), how in 0_u32..6, keyboard: bool) {
            let gear = if keyboard { Kind::Keyboard } else { Kind::Mouse };
            let layout = if keyboard { Layout::Keyboard } else { Layout::Mouse };
            let answer = get(Api::Eight, gear, Some(Shape::new(layout, None)), 1, Header { size, header_size, object, how });
            prop_assert_eq!(answer == Answer::Buffer, size == 20 && header_size == 16 && how == 0 && object == 0);
        }

        /// 読むだけのプロパティは、大きさの合う装置の引数なら書けない。
        #[test]
        fn read_only_properties_are_never_written(id in prop::sample::select(vec![3_u32, 8, 12, 16, 24, 25, 26]), keyboard: bool) {
            let gear = if keyboard { Kind::Keyboard } else { Kind::Mouse };
            let size = super::size_of(id).unwrap();
            prop_assert_eq!(set(Api::Eight, gear, None, id, Header { size, header_size: 16, object: 0, how: 0 }), Change::Fail(super::DIERR_READONLY));
        }

        /// dinput.dll の装置は、dinput8 で足されたプロパティを指せず、他の測った番号は dinput8.dll と同じ。
        #[test]
        fn classic_devices_lack_the_newer_properties(id in prop_oneof![Just(1u32), Just(2), Just(3), Just(4), Just(7), Just(20), Just(22), Just(23)], object in 0..16u32) {
            let shape = Some(Shape::new(Layout::Mouse, None));
            let header = Header { size: match id { 4 => 24, 20 => 536, _ => 20 }, header_size: 16, object, how: 1 };
            let classic = get(Api::Classic, Kind::Mouse, shape, id, header);
            let eight = get(Api::Eight, Kind::Mouse, shape, id, header);
            if matches!(id, 20 | 22 | 23) && !matches!(eight, Answer::Fail(super::DIERR_OBJECTNOTFOUND)) {
                prop_assert_eq!(classic, Answer::Fail(super::DIERR_UNSUPPORTED));
            } else if !matches!(id, 20 | 22 | 23) {
                prop_assert_eq!(classic, eight);
            }
        }
    }
}
