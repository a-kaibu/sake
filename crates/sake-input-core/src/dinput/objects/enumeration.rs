//! EnumDevices で数える装置を決める。

use super::super::custom::Kind;
use super::super::guids::Instance;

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
pub(super) const KNOWN_DEVICE_FLAGS: u32 = 0x0007_0101;

/// DIEDFL_FORCEFEEDBACK。
pub(super) const FORCE_FEEDBACK: u32 = 0x100;

/// DIEDFL_INCLUDEALIASES。
pub(super) const INCLUDE_ALIASES: u32 = 0x1_0000;

/// 装置の種類の選び方。
#[derive(Clone, Copy)]
pub(super) enum Class {
    All,
    Mice,
    Keyboards,
    Neither,
}

/// `kind` の選ぶ装置。測っていなければ `None`。
pub(super) const fn class(kind: u32, classic: bool) -> Option<Result<Class, ()>> {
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
