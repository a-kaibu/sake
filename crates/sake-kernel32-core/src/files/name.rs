//! パスの名前の単位の分け方。

use sake_num::{Absent, OrAbsent as _};

/// ANSI 版の関数が受け取る名前の長さの上限 (終わりの 0 を含めない)。
pub const MAX_PATH_CHARS: usize = 259;
/// 区切りの `\`。
pub const BACKSLASH: u16 = 0x5C;
/// 区切りの `/`。
pub const SLASH: u16 = 0x2F;

/// パスの区切りの単位か。
///
/// # 契約
/// - 後: 0x5C か 0x2F なら真 @test(a_separator_is_one_of_two_units)
#[must_use]
pub const fn separator(unit: u16) -> bool {
    unit == BACKSLASH || unit == SLASH
}

/// コロンの文字。
pub const COLON: u16 = 0x3A;
/// 点の文字。
pub const DOT: u16 = 0x2E;
/// 空白の文字。
pub const SPACE: u16 = 0x20;

/// 単位の並び `units` が ASCII の `text` と、ASCII の大文字と小文字を区別せずに同じか。
///
/// # 契約
/// - 後: 長さが同じで、各々の単位が ASCII の大文字と小文字を区別せずに `text` のバイトと同じなら真 @test(device_names_ignore_case_and_extensions)
#[must_use]
pub fn ascii_eq(units: &[u16], text: &[u8]) -> bool {
    units.len() == text.len() && units.iter().zip(text).all(|(unit, byte)| u8::try_from(*unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(byte)))
}

/// 拡張子を除いた名前が、DOS のデバイスの名前か。
///
/// # 契約
/// - 後: 拡張子と後ろの空白を除いた名前 (UTF-16 の単位の並び) が DOS のデバイスの名前 (CON、PRN、AUX、NUL、CONIN$、CONOUT$、COM1-9、LPT1-9。大文字小文字を区別しない) か @test(device_names_ignore_case_and_extensions)
#[must_use]
pub fn is_device(part: &[u16]) -> bool {
    let mut stem = part.split(|unit| *unit == DOT).next().absent(Absent::Empty, part);
    while let Some((&SPACE, rest)) = stem.split_last() {
        stem = rest;
    }
    const FIXED: [&[u8]; 6] = [b"CON", b"PRN", b"AUX", b"NUL", b"CONIN$", b"CONOUT$"];
    if FIXED.iter().any(|name| ascii_eq(stem, name)) {
        return true;
    }
    let (head, digit) = stem.split_at_checked(3).absent(Absent::PastEnd, (stem, &[]));
    (ascii_eq(head, b"COM") || ascii_eq(head, b"LPT")) && matches!(digit, [0x31..=0x39])
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{ascii_eq, is_device, separator};

    proptest! {
        /// 区切りで分けた名前をつなぎ直せば、`/` を `\` にした元のパスになる。
        #[test]
        fn a_separator_is_one_of_two_units(units in prop::collection::vec(prop_oneof![Just(0x2Fu16), Just(0x5C), 0x20u16..0x80, any::<u16>()], 0..20)) {
            let names: Vec<&[u16]> = units.split(|unit| separator(*unit)).collect();
            prop_assert!(names.iter().all(|name| !name.contains(&0x2F) && !name.contains(&0x5C)));
            let wanted: Vec<u16> = units.iter().map(|unit| if *unit == 0x2F { 0x5C } else { *unit }).collect();
            prop_assert_eq!(names.join(&0x5C), wanted);
        }

        /// デバイスの名前は、ASCII の大文字と小文字、拡張子、後ろの空白によらない。
        #[test]
        fn device_names_ignore_case_and_extensions(at in 0_usize..8, lower in any::<bool>(), spaces in 0_usize..3, extension in "[a-z]{0,3}") {
            let fixed = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "COM1", "LPT9"];
            let base = fixed.get(at).copied().unwrap_or("CON");
            let base = if lower { base.to_ascii_lowercase() } else { base.to_owned() };
            let name: Vec<u16> = format!("{base}{}.{extension}", " ".repeat(spaces)).encode_utf16().collect();
            prop_assert!(is_device(&name));
            let other: Vec<u16> = format!("{base}x").encode_utf16().collect();
            prop_assert!(!is_device(&other));
            prop_assert!(ascii_eq(&other[..base.len()], base.to_ascii_uppercase().as_bytes()));
        }
    }
}
