//! DirectInput の装置のオブジェクト (軸・ボタン・キー) の一覧と、EnumObjects・GetObjectInfo・EnumDevices の答え。
//!
//! Windows 実機の値は guest/dinputobjects.golden。

mod enumeration;
pub use self::enumeration::{Listed, Request, Enumeration, enumerate};
mod records;
pub use self::records::{Form, instance_size, object_size, instance, record};
mod keys;
pub use self::keys::{Key, KEYBOARD};

use super::custom::Kind;
use super::guids::{AXES, BUTTON, KEY};
use super::layout::Axis;
use super::queue::{Shape, Source};

/// 引数の誤り (E_INVALIDARG)。
const DIERR_INVALIDPARAM: u32 = 0x8007_0057;
/// 指したオブジェクトが無い (ERROR_FILE_NOT_FOUND の HRESULT)。
const DIERR_OBJECTNOTFOUND: u32 = 0x8007_0002;
/// DIPH_BYUSAGE は指せない (E_NOTIMPL)。
const DIERR_UNSUPPORTED: u32 = 0x8000_4001;

/// マウスのボタンの名前。
const BUTTONS: [&str; 5] = ["Button 0", "Button 1", "Button 2", "Button 3", "Button 4"];
/// マウスの軸と名前。
const MOUSE_AXES: [(Axis, &str); 3] = [(Axis::X, "X-axis"), (Axis::Y, "Y-axis"), (Axis::Wheel, "Wheel")];
/// DIDFT_RELAXIS と DIDFT_PSHBUTTON。
const AXIS_TYPE: u32 = 0x01;
const BUTTON_TYPE: u32 = 0x04;
/// DIDOI_ASPECTPOSITION (軸の dwFlags)。
const ASPECT_POSITION: u32 = 0x100;
/// ボタンの dwOfs の始まり。
const BUTTON_OFFSET: u32 = 12;

/// 装置の一つのオブジェクト (DIDEVICEOBJECTINSTANCE の中身)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object {
    /// guidType。
    pub guid: [u8; 16],
    /// 形式を据えない置き場 (dwOfs)。
    pub offset: u32,
    /// dwType (DIDFT_* | 番号 << 8)。
    pub id: u32,
    /// dwFlags。
    pub flags: u32,
    /// tszName。
    pub name: &'static str,
    /// 据えた形式の中の出どころ。
    pub source: Source,
}

/// 番号 `instance` と種類 `kind` の dwType。
const fn id(kind: u32, instance: u32) -> u32 {
    kind | instance << 8
}

/// 装置のオブジェクトを Windows の並べる順に。`classic` は dinput.dll の装置。
///
/// # 契約
/// - 後: マウスは軸 3 つとボタン 5 つ、キーボードは dinput8.dll が 127、dinput.dll が 128 のキー。番号は重ならない @test(objects_have_distinct_ids) @test(sake::guests dinputobjects::the_default_host_matches_windows)
#[must_use]
pub fn objects(gear: Kind, classic: bool) -> Vec<Object> {
    let mut all = Vec::new();
    match gear {
        Kind::Mouse => {
            for ((axis, name), (guid, place)) in MOUSE_AXES.into_iter().zip(AXES.into_iter().zip(0_u32..)) {
                all.push(Object { guid, offset: place.saturating_mul(4), id: id(AXIS_TYPE, place), flags: ASPECT_POSITION, name, source: Source::Axis(axis) });
            }
            for (name, button) in BUTTONS.into_iter().zip(0_u8..) {
                let place = u32::from(button);
                all.push(Object { guid: BUTTON, offset: BUTTON_OFFSET.saturating_add(place), id: id(BUTTON_TYPE, place.saturating_add(3)), flags: 0, name, source: Source::Button(button) });
            }
        }
        Kind::Keyboard => {
            for each in KEYBOARD {
                let name = if classic { Some(each.classic) } else { each.name };
                if let Some(name) = name {
                    let place = u32::from(each.dik);
                    all.push(Object { guid: KEY, offset: place, id: id(BUTTON_TYPE, place), flags: 0, name, source: Source::Key(each.dik) });
                }
            }
        }
    }
    all
}

/// EnumObjects の dwFlags の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// DIERR_INVALIDPARAM。
    Invalid,
    /// Windows で測っていない。
    Unmeasured,
    /// どのオブジェクトにも当たらない。
    Nothing,
    /// この種類 (DIDFT_* の下の 8 ビット) のオブジェクト。0 は全て。
    Kinds(u32),
}

/// 使えない旗 (0x20 と 0x8000_0000)。
const INVALID_FLAGS: u32 = 0x8000_0020;
/// 測っていない旗。
const UNMEASURED_FLAGS: u32 = 0x6A00_0000;
/// 当たるオブジェクトの無い旗: 番号の欄、DIDFT_NODATA、DIDFT_FFACTUATOR、DIDFT_OUTPUT。
const EMPTY_FLAGS: u32 = 0x11FF_FF80;
/// 種類の欄。DIDFT_ALIAS (0x0400_0000) だけなら全て。
const KIND_FLAGS: u32 = 0x5F;

/// EnumObjects の dwFlags の選び方。
///
/// # 契約
/// - 後: 使えない旗があれば `Invalid`、測っていない旗があれば `Unmeasured`、番号や属性を求める旗があれば `Nothing`、他は種類の欄 @test(filters_select_by_kind) @test(sake::guests dinputobjects::the_default_host_matches_windows)
#[must_use]
pub const fn filter(flags: u32) -> Filter {
    if flags & INVALID_FLAGS != 0 {
        Filter::Invalid
    } else if flags & UNMEASURED_FLAGS != 0 {
        Filter::Unmeasured
    } else if flags & EMPTY_FLAGS != 0 {
        Filter::Nothing
    } else {
        Filter::Kinds(flags & KIND_FLAGS)
    }
}

/// `object` が種類の欄 `kinds` に当たるか。
///
/// # 契約
/// - 後: 0 は全て、他は dwType の種類が重なるもの @test(filters_select_by_kind)
#[must_use]
pub const fn matches(object: &Object, kinds: u32) -> bool {
    kinds == 0 || object.id & kinds != 0
}

/// GetObjectInfo の dwObj と dwHow。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// dwObj。
    pub object: u32,
    /// dwHow。
    pub how: u32,
}

/// GetObjectInfo の指すオブジェクト。無ければ返す失敗の値。
///
/// # 契約
/// - 後: DIPH_BYOFFSET は据えた形式 `shape` の置き場、DIPH_BYID は dwType の一致するもの。無ければ DIERR_OBJECTNOTFOUND。DIPH_BYUSAGE は E_NOTIMPL、他の dwHow は DIERR_INVALIDPARAM @test(every_object_is_found_by_its_id) @test(sake::guests dinputobjects::the_default_host_matches_windows)
pub fn find(all: &[Object], shape: Option<Shape>, wanted: Wanted) -> Result<Object, u32> {
    for object in all {
        let found = match wanted.how {
            1 => shape.is_some_and(|shape| shape.offset(object.source) == Some(wanted.object)),
            2 => object.id == wanted.object,
            3 => return Err(DIERR_UNSUPPORTED),
            _ => return Err(DIERR_INVALIDPARAM),
        };
        if found {
            return Ok(*object);
        }
    }
    Err(DIERR_OBJECTNOTFOUND)
}

#[cfg(test)]
mod tests;
