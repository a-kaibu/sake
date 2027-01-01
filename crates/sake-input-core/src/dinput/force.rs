//! 力の返りを持たない装置 (システムのキーボードとマウス) の、効果の方法の答え。Windows 実機の値は
//! guest/dinputmethods.golden (A と W、dinput.dll と dinput8.dll、取得の有無で同じ)。

use sake_winapi::encoding::Encoding;
use super::keyboard::Sizes;
use super::property::{DIERR_INVALIDPARAM, DIERR_UNSUPPORTED};

/// DI_OK。
const DI_OK: u32 = 0;
/// DIERR_DEVICENOTREG (その GUID の効果が無い)。
pub const DIERR_DEVICENOTREG: u32 = 0x8004_0154;
/// E_POINTER。
pub const E_POINTER: u32 = 0x8000_4003;
/// DIEFFECTINFO の大きさ (名前の欄は 260 文字)。
const fn effect_info_size(text: Encoding) -> u32 {
    text.pick(292, 552)
}

/// SendForceFeedbackCommand の命令 (DISFFC_RESET から DISFFC_SETACTUATORSOFF までの 6 ビット)。
const COMMANDS: u32 = 0x3F;

/// GetEffectInfo の答え (構造体には書かない)。
///
/// # 契約
/// - 後: dwSize がその幅の DIEFFECTINFO の大きさでなければ DIERR_INVALIDPARAM、合えば効果が無いので DIERR_DEVICENOTREG @test(only_the_own_size_reaches_the_lookup)
#[must_use]
pub const fn effect_info(text: Encoding, size: u32) -> u32 {
    if size == effect_info_size(text) { DIERR_DEVICENOTREG } else { DIERR_INVALIDPARAM }
}

/// Escape の答え。
///
/// # 契約
/// - 後: dwSize がその幅の DIEFFESCAPE の大きさでなければ DIERR_INVALIDPARAM、合えば E_NOTIMPL @test(only_the_own_size_reaches_the_driver)
#[must_use]
pub const fn escape(sizes: Sizes, size: u32) -> u32 {
    if size == sizes.escape { DIERR_UNSUPPORTED } else { DIERR_INVALIDPARAM }
}

/// SendForceFeedbackCommand の答え。
///
/// # 契約
/// - 後: 命令のビットがちょうど一つなら E_NOTIMPL、他は DIERR_INVALIDPARAM @test(a_command_is_one_known_bit)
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

    use super::{COMMANDS, Callback, DI_OK, DIERR_DEVICENOTREG, DIERR_INVALIDPARAM, DIERR_UNSUPPORTED, Sizes, Encoding, effect_info_size, command, effect_info, enumerate, escape};

    /// 端の値を多めに引く 32 ビットの値。
    fn word() -> impl Strategy<Value = u32> {
        prop_oneof![0..0x80u32, Just(Sizes::NARROW.escape), Just(Sizes::WIDE.escape), Just(292), Just(552), any::<u32>()]
    }

    proptest! {
        /// 効果を探すのは、その幅の構造体の大きさのときだけ。
        #[test]
        fn only_the_own_size_reaches_the_lookup(size in word()) {
            for text in [Encoding::Ansi, Encoding::Wide] {
                let expected = if size == effect_info_size(text) { DIERR_DEVICENOTREG } else { DIERR_INVALIDPARAM };
                prop_assert_eq!(effect_info(text, size), expected);
            }
        }

        /// ドライバに届くのは大きさの合う呼び出しだけ。
        #[test]
        fn only_the_own_size_reaches_the_driver(size in word()) {
            for sizes in [Sizes::NARROW, Sizes::WIDE] {
                prop_assert_eq!(escape(sizes, size) == DIERR_UNSUPPORTED, size == sizes.escape);
            }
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
