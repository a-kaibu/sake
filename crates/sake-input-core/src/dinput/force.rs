//! 力の返りを持たない装置 (システムのキーボードとマウス) の、効果の方法の答え。Windows 実機の値は
//! guest/dinputmethods.golden (A と W、dinput.dll と dinput8.dll、取得の有無で同じ)。

use super::property::{DIERR_INVALIDPARAM, DIERR_UNSUPPORTED};

/// DI_OK。
const DI_OK: u32 = 0;
/// DIERR_DEVICENOTREG (その GUID の効果が無い)。
pub const DIERR_DEVICENOTREG: u32 = 0x8004_0154;
/// E_POINTER。
pub const E_POINTER: u32 = 0x8000_4003;
/// DIEFFESCAPE の大きさ。
const ESCAPE_SIZE: u32 = 24;
/// SendForceFeedbackCommand の命令 (DISFFC_RESET から DISFFC_SETACTUATORSOFF までの 6 ビット)。
const COMMANDS: u32 = 0x3F;

/// 呼ばれたインターフェイスの文字の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// IDirectInputDevice8A。
    Ansi,
    /// IDirectInputDevice8W。
    Wide,
}

impl Text {
    /// DIEFFECTINFO の大きさ (名前の欄は 260 文字)。
    #[must_use]
    pub const fn effect_info_size(self) -> u32 {
        match self {
            Text::Ansi => 292,
            Text::Wide => 552,
        }
    }
}

/// GetEffectInfo の答え (構造体には書かない)。
///
/// # 契約
/// - 後: dwSize がその幅の DIEFFECTINFO の大きさでなければ DIERR_INVALIDPARAM、合えば効果が無いので DIERR_DEVICENOTREG @test(only_the_own_size_reaches_the_lookup)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub const fn effect_info(text: Text, size: u32) -> u32 {
    if size == text.effect_info_size() { DIERR_DEVICENOTREG } else { DIERR_INVALIDPARAM }
}

/// Escape の答え。
///
/// # 契約
/// - 後: dwSize が DIEFFESCAPE の大きさでなければ DIERR_INVALIDPARAM、合えば E_NOTIMPL @test(only_the_own_size_reaches_the_driver)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub const fn escape(size: u32) -> u32 {
    if size == ESCAPE_SIZE { DIERR_UNSUPPORTED } else { DIERR_INVALIDPARAM }
}

/// SendForceFeedbackCommand の答え。
///
/// # 契約
/// - 後: 命令のビットがちょうど一つなら E_NOTIMPL、他は DIERR_INVALIDPARAM @test(a_command_is_one_known_bit)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[must_use]
pub const fn command(flags: u32) -> u32 {
    if flags.is_power_of_two() && flags & !COMMANDS == 0 { DIERR_UNSUPPORTED } else { DIERR_INVALIDPARAM }
}

/// 呼び出し側の関数があるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callback {
    /// NULL。
    Null,
    /// 関数。
    Given,
}

/// EnumEffects・EnumCreatedEffectObjects の答え (効果が一つも無いので、呼び出し側の関数は呼ばない)。EnumEffects の
/// 種類はどの値でもよいので、`flags` に 0 を渡す。
///
/// # 契約
/// - 後: 関数が NULL か旗が 0 でなければ DIERR_INVALIDPARAM、他は DI_OK @test(enumeration_needs_a_callback_and_no_flags)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[must_use]
pub const fn enumerate(callback: Callback, flags: u32) -> u32 {
    match (callback, flags) {
        (Callback::Given, 0) => DI_OK,
        (Callback::Given | Callback::Null, _) => DIERR_INVALIDPARAM,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{COMMANDS, Callback, DI_OK, DIERR_DEVICENOTREG, DIERR_INVALIDPARAM, DIERR_UNSUPPORTED, ESCAPE_SIZE, Text, command, effect_info, enumerate, escape};

    /// 端の値を多めに引く 32 ビットの値。
    fn word() -> impl Strategy<Value = u32> {
        prop_oneof![0..0x80u32, Just(ESCAPE_SIZE), Just(292), Just(552), any::<u32>()]
    }

    proptest! {
        /// 効果を探すのは、その幅の構造体の大きさのときだけ。
        #[test]
        fn only_the_own_size_reaches_the_lookup(size in word()) {
            for text in [Text::Ansi, Text::Wide] {
                let expected = if size == text.effect_info_size() { DIERR_DEVICENOTREG } else { DIERR_INVALIDPARAM };
                prop_assert_eq!(effect_info(text, size), expected);
            }
        }

        /// ドライバに届くのは大きさの合う呼び出しだけ。
        #[test]
        fn only_the_own_size_reaches_the_driver(size in word()) {
            prop_assert_eq!(escape(size) == DIERR_UNSUPPORTED, size == ESCAPE_SIZE);
        }

        /// 受け付ける命令は、定義された 6 個のビットの一つだけ。
        #[test]
        fn a_command_is_one_known_bit(flags in word()) {
            let known = (0..6).any(|bit| flags == 1 << bit);
            prop_assert_eq!(command(flags) == DIERR_UNSUPPORTED, known);
            prop_assert_eq!(known, flags.is_power_of_two() && flags <= COMMANDS);
        }

        /// 列挙は、関数があって旗が無いときだけ成功する。
        #[test]
        fn enumeration_needs_a_callback_and_no_flags(flags in word()) {
            prop_assert_eq!(enumerate(Callback::Given, flags) == DI_OK, flags == 0);
            prop_assert_eq!(enumerate(Callback::Null, flags), DIERR_INVALIDPARAM);
        }
    }
}
