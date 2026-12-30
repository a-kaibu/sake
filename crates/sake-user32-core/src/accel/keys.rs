//! キーのメッセージと表の行の合い方。
//!
//! 全て Windows 実機 (guest/translateaccel.golden・accelkeys.golden・accelansi.golden、日本語版は accelkeys.ja-golden・accelansi.ja-golden)
//! で測った: 表の行を順に見る ([`matches`])。仮想キーの行は WM_KEYDOWN・WM_SYSKEYDOWN の wParam の全体と、押している Shift・Ctrl・Alt の組が
//! 行と全て等しいときに合う。文字の行は WM_CHAR・WM_SYSCHAR の文字が等しく、Alt を押しているかが FALT と同じときに合う (Shift と Ctrl は
//! 見ない)。A の関数は wParam の下位の二バイトを ANSI の文字として読む ([`typed`])。

use sake_kernel32_core::codepage::cp932::{self, Invalid, Untranslatable};
use sake_kernel32_core::codepage::{CodePage, western_unit};

use super::{FALT, FCONTROL, FSHIFT, FVIRTKEY, Row};

/// 932 の先頭のバイトの後に文字の無いバイトが続いたときの文字 (実機の RtlMultiByteToUnicodeN の既定の文字)。
pub(super) const JAPANESE_DEFAULT: u16 = 0x30FB;
/// 日本語の設定の WM_CHAR の wParam の、文字と合わなくなる印。
pub(super) const NEVER_TYPED: u32 = 1 << 31;

/// メッセージのキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// WM_KEYDOWN・WM_SYSKEYDOWN の仮想キー。
    Virtual(u32),
    /// WM_CHAR・WM_SYSCHAR の文字。
    Char(u32),
}

/// 押している修飾のキー `held` (FSHIFT・FCONTROL・FALT の組) の下で、キー `input` が行 `row` に合うか。
///
/// # 契約
/// - 後: 仮想キーの行は、仮想キーの全体と修飾の三つが全て等しければ真。文字の行は、文字の全体が等しく、FALT が Alt と同じなら真。仮想キーの行と文字は合わず、文字の行と仮想キーも合わない。行の他の印は見ない @kani(user_accel_matching) @test(sake::guests accelkeys::the_default_host_matches_windows)
#[must_use]
pub fn matches(row: Row, input: Input, held: u8) -> bool {
    let differing = row.flags ^ held;
    match input {
        Input::Virtual(vk) => row.flags & FVIRTKEY != 0 && u32::from(row.key) == vk && differing & (FSHIFT | FCONTROL | FALT) == 0,
        Input::Char(unit) => row.flags & FVIRTKEY == 0 && u32::from(row.key) == unit && differing & FALT == 0,
    }
}

/// 押している修飾のキー `held` の下で、キー `input` に合う最初の行の番号。
///
/// # 契約
/// - 拒む: 合う行が無ければ `None`
/// - 後: 表の順で最初の、[`matches`] の行の番号 @kani(user_accelerator_first_match) @test(sake::guests translateaccel::the_default_host_matches_windows)
#[must_use]
pub fn first_match(rows: &[Row], input: Input, held: u8) -> Option<u16> {
    for row in rows {
        if matches(*row, input, held) {
            return Some(row.cmd);
        }
    }
    None
}

/// 932 の二バイト `bytes` の、UTF-16 の二つの単位 (足りない単位は 0)。
///
/// # 契約
/// - 後: 先頭のバイトと次のバイトは一つの文字 (文字が無ければ U+30FB)、他のバイトは一つずつの文字。終わりに一つ残った先頭のバイトは文字にならず 0 @kani(user_accel_japanese_pair) @test(sake::guests japan::accelansi::the_japanese_host_matches_windows)
#[must_use]
pub(super) fn japanese_units([first, second]: [u8; 2]) -> [u16; 2] {
    let single = |byte: u8| match cp932::decode_one(byte, &[], Invalid::Replace) {
        Ok((unit, _)) if !cp932::is_lead(byte) => unit,
        Ok(_) | Err(Untranslatable) => 0,
    };
    if cp932::is_lead(first) {
        let unit = match cp932::decode_one(first, &[second], Invalid::Fail) {
            Ok((unit, _)) => unit,
            Err(Untranslatable) => JAPANESE_DEFAULT,
        };
        return [unit, 0];
    }
    [single(first), single(second)]
}

/// TranslateAcceleratorA が WM_CHAR (`system` なら WM_SYSCHAR) の wParam から文字の列として読む二バイト (読む順)。
///
/// # 契約
/// - 拒む: 日本語の設定の WM_CHAR で最上位のビットが立てば `None` (どの行とも合わない)
/// - 後: 下位のバイト、次のバイトの順。日本語の設定の WM_CHAR は、次のバイトが 0 でなければ逆の順 (先頭のバイトを上位に置く WM_CHAR の形)。他の上位の 16 ビットは見ない @kani(user_accel_typed_bytes) @test(sake::guests accelansi::the_default_host_matches_windows) @test(sake::guests japan::accelansi::the_japanese_host_matches_windows)
#[must_use]
pub const fn typed_bytes(pages: CodePage, wparam: u32, system: bool) -> Option<[u8; 2]> {
    let [low, high, _, _] = wparam.to_le_bytes();
    match pages {
        CodePage::Japanese if !system && wparam & NEVER_TYPED != 0 => None,
        CodePage::Japanese if !system && high != 0 => Some([high, low]),
        CodePage::Western | CodePage::Japanese => Some([low, high]),
    }
}

/// [`typed_bytes`] の二バイトの文字。
///
/// # 契約
/// - 後: 二バイトを `pages` の文字の列として読んだ UTF-16 の二つの単位の、最初を下位、次を上位に置いた値 (二つ目が文字なら 16 ビットのどの行とも合わない) @test(sake::guests accelansi::the_default_host_matches_windows) @test(sake::guests japan::accelansi::the_japanese_host_matches_windows)
#[must_use]
pub fn typed(pages: CodePage, bytes: [u8; 2]) -> u32 {
    let [first, second] = match pages {
        CodePage::Western => bytes.map(western_unit),
        CodePage::Japanese => japanese_units(bytes),
    };
    u32::from(second) << 16 | u32::from(first)
}
