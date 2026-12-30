//! 資源の名前と種類の引数を鍵にする。

use sake_pe::Key;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::refused;
use crate::cases::Kernel32Case;
use crate::counts::Digit16;

#[cfg(kani)]
mod proofs;

/// "#123" の名前の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    /// "#" と十進の数はその番号。
    Number,
    /// "#" で始まる名前は扱わない使い方。
    Refuse,
}

/// 名前の列の単位の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// ANSI (A の関数)。
    Ansi,
    /// UTF-16 (W の関数)。
    Wide,
}

/// 名前の長さの上限 (単位)。
const NAME_LIMIT: usize = 255;

/// [`key_of`] の、読めない番地を呼び出し元に返す形 (自分で受ける関数が使う)。
///
/// # 契約
/// - 拒む: [`key_of`] と同じ
/// - 後: [`key_of`] と同じ鍵。読めなければその失敗 @test(sake::guests enumres::the_default_host_matches_windows)
///
/// # Errors
/// 読めない番地は [`Halt::Fault`]、扱わない名前は扱わない使い方。
pub fn key_at(mut guest: Guest<'_>, (width, name): (Width, u32), hash: Hash) -> Result<Key, Halt> {
    if let [low, high, 0, 0] = name.to_le_bytes() {
        return Ok(Key::Id(u16::from_le_bytes([low, high])));
    }
    let limit = NAME_LIMIT.saturating_add(1);
    let too_long = || refused(Kernel32Case::ResourceNameTooLong);
    let text = match width {
        Width::Ansi => {
            let text = guest.c_string(Va::new(name), limit)?.ok_or_else(too_long)?;
            if !text.is_ascii() {
                return Err(refused(Kernel32Case::NonAsciiResourceName));
            }
            text
        }
        Width::Wide => {
            let units = guest.wide_string(Va::new(name), limit)?.ok_or_else(too_long)?;
            units.iter().map(|unit| ascii_unit(*unit)).collect::<Option<_>>().ok_or(refused(Kernel32Case::NonAsciiResourceName))?
        }
    };
    ascii_key(&text, hash)
}

/// ASCII の資源の名前 `text` の鍵。
///
/// # 契約
/// - 前: `text` は ASCII
/// - 拒む: `Hash::Refuse` で "#" で始まる名前、`Hash::Number` で "#" に 16 ビットに収まる十進の数が続かない名前なら `End`
/// - 後: `Hash::Number` で "#" と十進の数ならその番号、他は大文字にした UTF-16 の名前 @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない "#" の名前は扱わない使い方。
pub fn ascii_key(text: &[u8], hash: Hash) -> Result<Key, Halt> {
    if let Some(digits) = text.strip_prefix(b"#") {
        return match hash {
            Hash::Refuse => Err(refused(Kernel32Case::ResourceNameWithHash)),
            Hash::Number => hashed_id(digits).map(Key::Id).ok_or(refused(Kernel32Case::ResourceNameHashNotDecimal)),
        };
    }
    Ok(Key::Name(text.to_ascii_uppercase().iter().map(|byte| u16::from(*byte)).collect()))
}

/// UTF-16 の名前の一語の ASCII のバイト。
///
/// # 契約
/// - 拒む: 0x80 以上の語なら `None`
/// - 後: 0x7F までの語はそのバイト @kani(resource_wide_ascii_units) @test(sake::guests findresw::the_default_host_matches_windows)
#[must_use]
const fn ascii_unit(unit: u16) -> Option<u8> {
    if unit < 0x80 { Some(unit.to_le_bytes()[0]) } else { None }
}

/// "#" の後の十進の数字の番号。
///
/// # 契約
/// - 拒む: 空、十進の数字でない文字、16 ビットを超える数なら `None`
/// - 後: 十進の数の番号 @test(sake::guests findres::the_default_host_matches_windows)
fn hashed_id(digits: &[u8]) -> Option<u16> {
    if digits.is_empty() {
        return None;
    }
    let mut value: u16 = 0;
    for &digit in digits {
        if !digit.is_ascii_digit() {
            return None;
        }
        value = (Digit16 { value, digit }).read()?;
    }
    Some(value)
}
