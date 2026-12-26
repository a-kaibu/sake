//! DirectInput の装置のオブジェクト (軸・ボタン・キー) の一覧と、EnumObjects・GetObjectInfo・EnumDevices の答え。
//!
//! Windows 実機の値は guest/dinputobjects.golden。

use sake_num::host_len;

use super::caps::device_type;
use super::custom::Kind;
use super::guids::{AXES, BUTTON, Instance, KEY, Named, instance_guid};
use super::layout::Axis;
use super::queue::{Shape, Source};

/// 引数の誤り (E_INVALIDARG)。
const DIERR_INVALIDPARAM: u32 = 0x8007_0057;
/// 指したオブジェクトが無い (ERROR_FILE_NOT_FOUND の HRESULT)。
const DIERR_OBJECTNOTFOUND: u32 = 0x8007_0002;
/// DIPH_BYUSAGE は指せない (E_NOTIMPL)。
const DIERR_UNSUPPORTED: u32 = 0x8000_4001;

/// キーボードの一つのキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// DIK_* (dwOfs と番号)。
    pub dik: u8,
    /// dinput8.dll の名前 (並ばないキーは `None`)。
    pub name: Option<&'static str>,
    /// dinput.dll の名前。
    pub classic: &'static str,
}

/// [`Key`] を作る。
const fn key(dik: u8, name: Option<&'static str>, classic: &'static str) -> Key {
    Key { dik, name, classic }
}

/// システムのキーボードのキー (DIK_*) を番号の順に。
pub const KEYBOARD: [Key; 128] = [
    key(0x01, Some("Esc"), "Escape"),
    key(0x02, Some("1"), "1"),
    key(0x03, Some("2"), "2"),
    key(0x04, Some("3"), "3"),
    key(0x05, Some("4"), "4"),
    key(0x06, Some("5"), "5"),
    key(0x07, Some("6"), "6"),
    key(0x08, Some("7"), "7"),
    key(0x09, Some("8"), "8"),
    key(0x0A, Some("9"), "9"),
    key(0x0B, Some("0"), "0"),
    key(0x0C, Some("-"), "-"),
    key(0x0D, Some("="), "="),
    key(0x0E, Some("Backspace"), "Backspace"),
    key(0x0F, Some("Tab"), "Tab"),
    key(0x10, Some("Q"), "Q"),
    key(0x11, Some("W"), "W"),
    key(0x12, Some("E"), "E"),
    key(0x13, Some("R"), "R"),
    key(0x14, Some("T"), "T"),
    key(0x15, Some("Y"), "Y"),
    key(0x16, Some("U"), "U"),
    key(0x17, Some("I"), "I"),
    key(0x18, Some("O"), "O"),
    key(0x19, Some("P"), "P"),
    key(0x1A, Some("["), "["),
    key(0x1B, Some("]"), "]"),
    key(0x1C, Some("Enter"), "Enter"),
    key(0x1D, Some("Ctrl"), "Left Ctrl"),
    key(0x1E, Some("A"), "A"),
    key(0x1F, Some("S"), "S"),
    key(0x20, Some("D"), "D"),
    key(0x21, Some("F"), "F"),
    key(0x22, Some("G"), "G"),
    key(0x23, Some("H"), "H"),
    key(0x24, Some("J"), "J"),
    key(0x25, Some("K"), "K"),
    key(0x26, Some("L"), "L"),
    key(0x27, Some(";"), ";"),
    key(0x28, Some("'"), "'"),
    key(0x29, Some("`"), "`"),
    key(0x2A, Some("Shift"), "Left Shift"),
    key(0x2B, Some("\\"), "\\"),
    key(0x2C, Some("Z"), "Z"),
    key(0x2D, Some("X"), "X"),
    key(0x2E, Some("C"), "C"),
    key(0x2F, Some("V"), "V"),
    key(0x30, Some("B"), "B"),
    key(0x31, Some("N"), "N"),
    key(0x32, Some("M"), "M"),
    key(0x33, Some(","), ","),
    key(0x34, Some("."), "."),
    key(0x35, Some("/"), "/"),
    key(0x36, Some("Right Shift"), "Right Shift"),
    key(0x37, Some("*"), "Numpad *"),
    key(0x38, Some("Alt"), "Left Alt"),
    key(0x39, Some("Space"), "Space"),
    key(0x3A, Some("Caps Lock"), "CapsLock"),
    key(0x3B, Some("F1"), "F1"),
    key(0x3C, Some("F2"), "F2"),
    key(0x3D, Some("F3"), "F3"),
    key(0x3E, Some("F4"), "F4"),
    key(0x3F, Some("F5"), "F5"),
    key(0x40, Some("F6"), "F6"),
    key(0x41, Some("F7"), "F7"),
    key(0x42, Some("F8"), "F8"),
    key(0x43, Some("F9"), "F9"),
    key(0x44, Some("F10"), "F10"),
    key(0x45, Some("Num Lock"), "NumLock"),
    key(0x46, Some("Scroll Lock"), "ScrollLock"),
    key(0x47, Some("Num 7"), "Numpad 7"),
    key(0x48, Some("Num 8"), "Numpad 8"),
    key(0x49, Some("Num 9"), "Numpad 9"),
    key(0x4A, Some("-"), "Numpad -"),
    key(0x4B, Some("Num 4"), "Numpad 4"),
    key(0x4C, Some("Num 5"), "Numpad 5"),
    key(0x4D, Some("Num 6"), "Numpad 6"),
    key(0x4E, Some("+"), "Numpad +"),
    key(0x4F, Some("Num 1"), "Numpad 1"),
    key(0x50, Some("Num 2"), "Numpad 2"),
    key(0x51, Some("Num 3"), "Numpad 3"),
    key(0x52, Some("Num 0"), "Numpad 0"),
    key(0x53, Some("Num Del"), "Numpad ."),
    key(0x56, Some("\\"), "OEM Key 102"),
    key(0x57, Some("F11"), "F11"),
    key(0x58, Some("F12"), "F12"),
    key(0x73, None, "Non-US / ?"),
    key(0x7E, Some("F15"), "Non-US Numpad ."),
    key(0x90, Some("Prev Track"), "Prev Track"),
    key(0x99, Some("Next Track"), "Next Track"),
    key(0x9C, Some("Num Enter"), "Numpad Enter"),
    key(0x9D, Some("Right Ctrl"), "Right Ctrl"),
    key(0xA0, Some("Mute"), "Mute"),
    key(0xA1, Some("Calculator"), "Calculator"),
    key(0xA2, Some("Play/Pause"), "Play/Pause"),
    key(0xA4, Some("Media Stop"), "Media Stop"),
    key(0xAE, Some("Volume -"), "Volume -"),
    key(0xB0, Some("Volume +"), "Volume +"),
    key(0xB2, Some("Web/Home"), "Web/Home"),
    key(0xB5, Some("Num /"), "Numpad /"),
    key(0xB7, Some("Prnt Scrn"), "SysRq"),
    key(0xB8, Some("Right Alt"), "Right Alt"),
    key(0xC5, Some("Pause"), "Pause"),
    key(0xC7, Some("Home"), "Home"),
    key(0xC8, Some("Up"), "Up Arrow"),
    key(0xC9, Some("Page Up"), "PgUp"),
    key(0xCB, Some("Left"), "Left Arrow"),
    key(0xCD, Some("Right"), "Right Arrow"),
    key(0xCF, Some("End"), "End"),
    key(0xD0, Some("Down"), "Down Arrow"),
    key(0xD1, Some("Page Down"), "PgDn"),
    key(0xD2, Some("Insert"), "Insert"),
    key(0xD3, Some("Delete"), "Delete"),
    key(0xDB, Some("Left Windows"), "Left Win"),
    key(0xDC, Some("Right Windows"), "Right Win"),
    key(0xDD, Some("Application"), "AppMenu"),
    key(0xDE, Some("Power"), "Power"),
    key(0xDF, Some("Sleep"), "Sleep"),
    key(0xE3, Some("Wake"), "Wake"),
    key(0xE5, Some("Search"), "Search"),
    key(0xE6, Some("Favorites"), "Favorites"),
    key(0xE7, Some("Refresh"), "Refresh"),
    key(0xE8, Some("Web Stop"), "Web Stop"),
    key(0xE9, Some("Forward"), "Forward"),
    key(0xEA, Some("Back"), "Back"),
    key(0xEB, Some("My Computer"), "My Computer"),
    key(0xEC, Some("Mail"), "Mail"),
    key(0xED, Some("Media"), "Media"),
];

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
///
/// 篩型で絞らない: 世代はどちらでも (表を写すだけ)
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
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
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
///
/// 篩型で絞らない: 欄はどの値でも (比べるだけ)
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
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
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

/// EnumDevices の装置の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listed {
    /// キーボードかマウスか。
    pub gear: Kind,
    /// システムの装置か、エミュレーションの別名か。
    pub instance: Instance,
}

/// EnumDevices の種類と旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// dwDevType (DirectInput 8 はクラスか型、DirectInput は DIDEVTYPE_*)。
    pub kind: u32,
    /// DIEDFL_*。
    pub flags: u32,
}

/// EnumDevices の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Enumeration {
    /// DIERR_INVALIDPARAM。
    Invalid,
    /// Windows で測っていない。
    Unmeasured,
    /// この順に呼び返しを呼ぶ (空もある)。
    Devices(Vec<Listed>),
}

/// DIEDFL_* の全て (ATTACHEDONLY・FORCEFEEDBACK・INCLUDEALIASES・INCLUDEPHANTOMS・INCLUDEHIDDEN)。
const KNOWN_DEVICE_FLAGS: u32 = 0x0007_0101;
/// DIEDFL_FORCEFEEDBACK。
const FORCE_FEEDBACK: u32 = 0x100;
/// DIEDFL_INCLUDEALIASES。
const INCLUDE_ALIASES: u32 = 0x1_0000;

/// 装置の種類の選び方。
#[derive(Clone, Copy)]
enum Class {
    All,
    Mice,
    Keyboards,
    Neither,
}

/// `kind` の選ぶ装置。測っていなければ `None`。
const fn class(kind: u32, classic: bool) -> Option<Result<Class, ()>> {
    Some(match (kind, classic) {
        (0, _) => Ok(Class::All),
        (2, _) | (0x12, false) => Ok(Class::Mice),
        (3, _) | (0x13, false) => Ok(Class::Keyboards),
        (4, _) | (1 | 0x11 | 0x14, false) => Ok(Class::Neither),
        (5, _) => Err(()),
        _ => return None,
    })
}

/// EnumDevices の呼び返しに渡す装置。`classic` は dinput.dll。
///
/// # 契約
/// - 後: 知らない旗か種類 5 は `Invalid`、測っていない種類は `Unmeasured`。他はマウス、キーボードの順で、DIEDFL_INCLUDEALIASES はそれぞれの後にエミュレーションの二つを足す。DIEDFL_FORCEFEEDBACK は何も並べない @test(enumeration_lists_mice_first) @test(sake::guests dinputobjects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類と旗はどの値でも (比べるだけ)
#[must_use]
pub fn enumerate(request: Request, classic: bool) -> Enumeration {
    if request.flags & !KNOWN_DEVICE_FLAGS != 0 {
        return Enumeration::Invalid;
    }
    let class = match class(request.kind, classic) {
        Some(Ok(class)) => class,
        Some(Err(())) => return Enumeration::Invalid,
        None => return Enumeration::Unmeasured,
    };
    let mut listed = Vec::new();
    if request.flags & FORCE_FEEDBACK != 0 {
        return Enumeration::Devices(listed);
    }
    for (gear, wanted) in [(Kind::Mouse, matches!(class, Class::All | Class::Mice)), (Kind::Keyboard, matches!(class, Class::All | Class::Keyboards))] {
        if wanted {
            listed.push(Listed { gear, instance: Instance::System });
            if request.flags & INCLUDE_ALIASES != 0 {
                listed.push(Listed { gear, instance: Instance::Emulated });
                listed.push(Listed { gear, instance: Instance::Emulated2 });
            }
        }
    }
    Enumeration::Devices(listed)
}

/// 構造体の文字の形と世代。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form {
    /// dinput.dll (dwDevType の番号が違う)。
    pub classic: bool,
    /// W の構造体。
    pub wide: bool,
}

/// tszName の文字数。
const NAME: usize = 260;

/// 呼び出し側の dwSize が、DIDEVICEINSTANCE の受け取れる大きさか。
///
/// # 契約
/// - 後: A は 0x244 と DirectX 3 の 0x230、W は 0x44C と 0x438 @test(sake::guests dinputobjects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub const fn instance_size(size: u32, wide: bool) -> bool {
    matches!((size, wide), (0x244 | 0x230, false) | (0x44C | 0x438, true))
}

/// 呼び出し側の dwSize が、DIDEVICEOBJECTINSTANCE の受け取れる大きさか。
///
/// # 契約
/// - 後: A は 0x13C と DirectX 3 の 0x124、W は 0x240 と 0x228 @test(sake::guests dinputobjects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub const fn object_size(size: u32, wide: bool) -> bool {
    matches!((size, wide), (0x13C | 0x124, false) | (0x240 | 0x228, true))
}

/// DIDEVICEINSTANCE・DIDEVICEOBJECTINSTANCE の書く中身を順に足すもの。
struct Record {
    bytes: Vec<u8>,
    wide: bool,
}

impl Record {
    /// dwSize で始まる中身。
    fn new(size: u32, wide: bool) -> Self {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&size.to_le_bytes());
        Self { bytes, wide }
    }

    /// 語。
    fn word(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// GUID。
    fn guid(&mut self, value: [u8; 16]) {
        self.bytes.extend_from_slice(&value);
    }

    /// 260 文字の欄 (名前の後は 0)。
    fn name(&mut self, text: &str) {
        let units = text.bytes().chain(core::iter::repeat(0)).take(NAME);
        for unit in units {
            self.bytes.push(unit);
            if self.wide {
                self.bytes.push(0);
            }
        }
    }

    /// 残りを 0 にして dwSize の長さにする。
    fn sized(mut self, size: u32) -> Vec<u8> {
        self.bytes.resize(host_len(size), 0);
        self.bytes
    }
}

/// 装置 `listed` の DIDEVICEINSTANCE を `size` バイト。
///
/// # 契約
/// - 後: 長さは `size` @test(records_have_their_size) @test(sake::guests dinputobjects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (その長さに切るだけ)
#[must_use]
pub fn instance(listed: Listed, form: Form, size: u32) -> Vec<u8> {
    let name = match listed.gear {
        Kind::Keyboard => "Keyboard",
        Kind::Mouse => "Mouse",
    };
    let mut record = Record::new(size, form.wide);
    record.guid(instance_guid(Named { gear: listed.gear, instance: listed.instance }));
    record.guid(instance_guid(Named { gear: listed.gear, instance: Instance::System }));
    record.word(device_type(listed.gear, form.classic));
    record.name(name);
    record.name(name);
    record.sized(size)
}

/// オブジェクト `object` の DIDEVICEOBJECTINSTANCE を `size` バイト。
///
/// # 契約
/// - 後: 長さは `size` @test(records_have_their_size) @test(sake::guests dinputobjects::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (その長さに切るだけ)
#[must_use]
pub fn record(object: &Object, wide: bool, size: u32) -> Vec<u8> {
    let mut record = Record::new(size, wide);
    record.guid(object.guid);
    record.word(object.offset);
    record.word(object.id);
    record.word(object.flags);
    record.name(object.name);
    record.sized(size)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Enumeration, Filter, Form, Instance, Listed, Request, Wanted, enumerate, filter, find, instance, instance_size, matches, objects, record};
    use crate::dinput::custom::Kind;

    #[test]
    fn objects_have_distinct_ids() {
        for (gear, classic, count) in [(Kind::Mouse, false, 8), (Kind::Mouse, true, 8), (Kind::Keyboard, false, 127), (Kind::Keyboard, true, 128)] {
            let all = objects(gear, classic);
            let mut ids: Vec<u32> = all.iter().map(|object| object.id).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!((all.len(), ids.len()), (count, count));
        }
    }

    proptest! {
        /// 並ぶ装置はマウスがキーボードより前で、旗の無い全ては二つだけ。
        #[test]
        fn enumeration_lists_mice_first(kind in 0_u32..24, flags: u32, classic: bool) {
            if let Enumeration::Devices(listed) = enumerate(Request { kind, flags: flags & 0x0007_0101 }, classic) {
                prop_assert!(listed.iter().skip_while(|each| each.gear != Kind::Keyboard).all(|each| each.gear == Kind::Keyboard));
                prop_assert!(listed.len() <= 6);
            }
        }

        /// 書く中身は dwSize の長さで、dwSize で始まる。
        #[test]
        fn records_have_their_size(size in 4_u32..0x500, wide: bool, classic: bool) {
            let listed = Listed { gear: Kind::Mouse, instance: Instance::Emulated };
            let bytes = instance(listed, Form { classic, wide }, size);
            prop_assert_eq!(bytes.len(), sake_num::host_len(size));
            prop_assert_eq!(bytes.get(..4), Some(&size.to_le_bytes()[..]));
            for object in objects(Kind::Mouse, classic) {
                prop_assert_eq!(record(&object, wide, size).len(), sake_num::host_len(size));
            }
        }

        /// W の構造体は、名前二つ (260 文字ずつ) が 1 文字に 1 バイト増えた分だけ A の構造体より大きい。
        #[test]
        fn wide_records_hold_wider_names(size in prop_oneof![prop::sample::select(vec![0x230_u32, 0x244, 0x438, 0x44C]), 0x200_u32..0x480, any::<u32>()]) {
            prop_assert_eq!(instance_size(size, false), size == 0x230 || size == 0x244);
            prop_assert_eq!(instance_size(size, true), size.checked_sub(520).is_some_and(|narrow| instance_size(narrow, false)));
        }

        /// 種類の欄に当たるオブジェクトだけを選ぶ。
        #[test]
        fn filters_select_by_kind(flags: u32) {
            if let Filter::Kinds(kinds) = filter(flags) {
                for object in objects(Kind::Mouse, false) {
                    prop_assert_eq!(matches(&object, kinds), kinds == 0 || object.id & flags & 0x5F != 0);
                }
            }
        }

        /// どのオブジェクトも、その dwType で見つかる。
        #[test]
        fn every_object_is_found_by_its_id(index in any::<prop::sample::Index>(), keyboard: bool, classic: bool) {
            let all = objects(if keyboard { Kind::Keyboard } else { Kind::Mouse }, classic);
            let object = *index.get(&all);
            prop_assert_eq!(find(&all, None, Wanted { object: object.id, how: 2 }), Ok(object));
        }
    }
}
