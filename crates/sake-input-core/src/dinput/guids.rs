//! dinput.h の、オブジェクトの種類の GUID。

use sake_num::guid;
use sake_save::Save;

use super::custom::Kind;

/// GUID_Key。
pub const KEY: [u8; 16] = guid(0x5572_8220, 0xD33C, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00]);

/// GUID_Button。
pub const BUTTON: [u8; 16] = axis(0xA36D_02F0);

/// GUID_XAxis・GUID_YAxis・GUID_ZAxis。
pub const AXES: [[u8; 16]; 3] = [axis(0xA36D_02E0), axis(0xA36D_02E1), axis(0xA36D_02E2)];

/// 最初の語が `data1` の、軸の GUID。
const fn axis(data1: u32) -> [u8; 16] {
    guid(data1, 0xC9F3, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00])
}

/// GUID_SysKeyboard と GUID_SysMouse の最初の語。
const SYSTEM_KEYBOARD: u32 = 0x6F1D_2B61;
const SYSTEM_MOUSE: u32 = 0x6F1D_2B60;
/// エミュレーションの別名の最初の語: GUID_SysMouseEm・GUID_SysMouseEm2・GUID_SysKeyboardEm・GUID_SysKeyboardEm2。
const EMULATED_MOUSE: u32 = 0x6F1D_2B80;
const EMULATED_MOUSE_2: u32 = 0x6F1D_2B81;
const EMULATED_KEYBOARD: u32 = 0x6F1D_2B82;
const EMULATED_KEYBOARD_2: u32 = 0x6F1D_2B83;

/// システムの装置か、その別名か。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Instance {
    /// システムの装置。
    #[save(1)]
    System,
    /// エミュレーションの別名の一つ目。
    #[save(2)]
    Emulated,
    /// エミュレーションの別名の二つ目。
    #[save(3)]
    Emulated2,
}

/// 装置の GUID の指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named {
    /// キーボードかマウスか。
    pub gear: Kind,
    /// システムの装置か別名か。
    pub instance: Instance,
}

/// 最初の語が `data1` の、dinput.h の決まった装置の GUID。
///
/// # 契約
/// - 後: 他の欄は D5A0-11CF-BFC7-444553540000 @test(named_and_instance_guid_agree)
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[must_use]
pub const fn system_device(data1: u32) -> [u8; 16] {
    guid(data1, 0xD5A0, 0x11CF, [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00])
}

/// 装置の GUID `data1` のシステムの装置か別名。
///
/// # 契約
/// - 後: GUID_SysKeyboard・GUID_SysMouse とそれらの別名の四つは、その装置。他は `None` @test(sake::guests dinputobjects::the_default_host_matches_windows)
///
/// 篩型で絞らない: GUID はどの値でも (比べるだけ)
#[must_use]
pub const fn named(data1: u32) -> Option<Named> {
    let (gear, instance) = match data1 {
        SYSTEM_KEYBOARD => (Kind::Keyboard, Instance::System),
        SYSTEM_MOUSE => (Kind::Mouse, Instance::System),
        EMULATED_MOUSE => (Kind::Mouse, Instance::Emulated),
        EMULATED_MOUSE_2 => (Kind::Mouse, Instance::Emulated2),
        EMULATED_KEYBOARD => (Kind::Keyboard, Instance::Emulated),
        EMULATED_KEYBOARD_2 => (Kind::Keyboard, Instance::Emulated2),
        _ => return None,
    };
    Some(Named { gear, instance })
}

/// 装置の GUID (guidInstance)。
///
/// # 契約
/// - 後: [`named`] の逆 @test(named_and_instance_guid_agree)
///
/// 篩型で絞らない: 列挙だけ
#[must_use]
pub(super) const fn instance_guid(named: Named) -> [u8; 16] {
    system_device(match (named.gear, named.instance) {
        (Kind::Keyboard, Instance::System) => SYSTEM_KEYBOARD,
        (Kind::Mouse, Instance::System) => SYSTEM_MOUSE,
        (Kind::Mouse, Instance::Emulated) => EMULATED_MOUSE,
        (Kind::Mouse, Instance::Emulated2) => EMULATED_MOUSE_2,
        (Kind::Keyboard, Instance::Emulated) => EMULATED_KEYBOARD,
        (Kind::Keyboard, Instance::Emulated2) => EMULATED_KEYBOARD_2,
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Instance, Named, instance_guid, named, system_device};
    use crate::dinput::custom::Kind;

    proptest! {
        /// 名前の付く番号は測った六つだけで、付いた名前の GUID の頭は元の番号。
        #[test]
        fn a_name_gives_back_its_number(data1 in prop_oneof![0x6F1D_2B58_u32..0x6F1D_2B90, any::<u32>()]) {
            let known = matches!(data1, 0x6F1D_2B60 | 0x6F1D_2B61 | 0x6F1D_2B80..=0x6F1D_2B83);
            prop_assert_eq!(named(data1).map(instance_guid), known.then(|| system_device(data1)));
        }
    }

    #[test]
    fn named_and_instance_guid_agree() {
        for gear in [Kind::Keyboard, Kind::Mouse] {
            for instance in [Instance::System, Instance::Emulated, Instance::Emulated2] {
                let wanted = Named { gear, instance };
                let [a, b, c, d, ..] = instance_guid(wanted);
                assert_eq!(named(u32::from_le_bytes([a, b, c, d])), Some(wanted));
            }
        }
    }
}
