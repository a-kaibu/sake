//! DirectInput8Create と DirectInputCreateA の引数の規則。

use super::object::Edition;
use crate::win::error::WinError;

/// dinput8.dll の作れる版 (DIRECTINPUT_VERSION)。
const VERSION: u32 = 0x0800;
/// dinput.dll の作れる最も新しい版。
const CLASSIC_VERSION: u32 = 0x0700;
/// DIERR_NOTINITIALIZED (版が 0)。
const DIERR_NOTINITIALIZED: u32 = 0x8007_0015;
/// DIERR_OLDDIRECTINPUTVERSION (新しすぎる版)。
const DIERR_OLDDIRECTINPUTVERSION: u32 = 0x8007_047E;
/// DIERR_BETADIRECTINPUTVERSION (古い版)。
const DIERR_BETADIRECTINPUTVERSION: u32 = 0x8007_0481;

/// 世代 `edition` の DLL に版 `version` を求めた失敗の値。
///
/// # 契約
/// - 拒む: 失敗しない版 (dinput8.dll は 0x0800、dinput.dll は 0x0300・0x0500・0x050A・0x05B2・0x0602・0x061A・0x0700) は `None`
/// - 後: 0 は DIERR_NOTINITIALIZED、古い版は DIERR_BETADIRECTINPUTVERSION、新しい版は DIERR_OLDDIRECTINPUTVERSION @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinput5::the_default_host_matches_windows) @kani(dinput_version)
///
/// 篩型で絞らない: 版はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Edition, u32) -> Option<u32>)]
pub(crate) const fn version_failure(edition: Edition, version: u32) -> Option<u32> {
    let (known, newest) = match edition {
        Edition::Classic => (matches!(version, 0x0300 | 0x0500 | 0x050A | 0x05B2 | 0x0602 | 0x061A | CLASSIC_VERSION), CLASSIC_VERSION),
        Edition::Eight => (version == VERSION, VERSION),
    };
    if known {
        None
    } else if version == 0 {
        Some(DIERR_NOTINITIALIZED)
    } else if version < newest {
        Some(DIERR_BETADIRECTINPUTVERSION)
    } else {
        Some(DIERR_OLDDIRECTINPUTVERSION)
    }
}

/// EnumDevices(`kind`, `flags`) の答え (呼び返しは別に確かめる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Enumeration {
    /// つながった装置が無い: 呼び返しを呼ばずに DI_OK。
    Nothing,
    /// DIERR_INVALIDPARAM。
    Invalid,
    /// Windows で測っていない。
    Unmeasured,
}

/// DI8DEVCLASS_GAMECTRL。
const GAME_CONTROLLERS: u32 = 4;
/// DIEDFL_ATTACHEDONLY。
const ATTACHED_ONLY: u32 = 1;
/// DIEDFL_* の全て (ATTACHEDONLY・FORCEFEEDBACK・INCLUDEALIASES・INCLUDEPHANTOMS・INCLUDEHIDDEN)。
const KNOWN_FLAGS: u32 = 0x0007_0101;

/// EnumDevices の種類と旗の答え。sake の機械にはゲームコントローラーがつながっていない。
///
/// # 契約
/// - 拒む: ゲームコントローラーのつながったものの他は `Unmeasured`
/// - 後: 知らない旗があれば `Invalid`。ゲームコントローラー (dinput.dll の DIDEVTYPE_JOYSTICK も同じ 4) のつながったものは `Nothing` @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows) @kani(dinput_enumeration)
///
/// 篩型で絞らない: 種類と旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Enumeration)]
pub(super) const fn enumeration(kind: u32, flags: u32) -> Enumeration {
    if kind != GAME_CONTROLLERS {
        Enumeration::Unmeasured
    } else if flags & !KNOWN_FLAGS != 0 {
        Enumeration::Invalid
    } else if flags == ATTACHED_ONLY {
        Enumeration::Nothing
    } else {
        Enumeration::Unmeasured
    }
}

/// つながったゲームコントローラーの無い EnumDevices の後の最後のエラー。
///
/// # 契約
/// - 後: dinput.dll は 0、dinput8.dll は ERROR_INSUFFICIENT_BUFFER @test(sake::guests dinput8::the_default_host_matches_windows) @test(sake::guests dinputwheel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 世代を見るだけ
#[flux_rs::spec(fn(Edition) -> WinError)]
pub(super) const fn error_after_enumeration(edition: Edition) -> WinError {
    match edition {
        Edition::Classic => WinError::SUCCESS,
        Edition::Eight => WinError::INSUFFICIENT_BUFFER,
    }
}
