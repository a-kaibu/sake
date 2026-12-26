//! 8.3 の名前の形と、OEM の大文字 (guest/localeids.golden)。

#[cfg(kani)]
mod proofs;

include!(concat!(env!("OUT_DIR"), "/oem_upper_table.rs"));

/// 8.3 の名前の最大の長さ。
pub const NAME_LIMIT: usize = 12;

/// 空白。
pub const SPACE: u8 = b' ';

/// 点。
const DOT: u8 = b'.';

/// OEM のバイトの名前 `name` が 8.3 の形か。
///
/// # 契約
/// - 後: 空・`.`・`..` か、8 バイトまでの空でない名前だけか、それに点と 3 バイトまでの空でない拡張子が続き、点は一つまでで、名前も拡張子も空白で終わらなければ真 @kani(dos_name_shapes) @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn dos_shaped(name: &[u8]) -> bool {
    if name.is_empty() || name == [DOT] || name == [DOT, DOT] {
        return true;
    }
    let (mut base, mut extension, mut last) = (0_usize, None, SPACE);
    for &byte in name {
        if byte == DOT {
            if last == SPACE || extension.is_some() {
                return false;
            }
            extension = Some(0_usize);
        } else {
            match extension.as_mut() {
                Some(count) => *count = count.saturating_add(1),
                None => base = base.saturating_add(1),
            }
        }
        last = byte;
    }
    last != SPACE && last != DOT && base <= 8 && extension.is_none_or(|count| count <= 3)
}

/// 単位 `unit` の大文字の OEM のバイト。
///
/// # 契約
/// - 拒む: 名前に使えない文字は `None`
/// - 後: 空白と点はそのまま、他は [`OEM_UPPER`] のバイト @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
fn oem_upper(unit: u16) -> Option<u8> {
    if unit == u16::from(SPACE) {
        return Some(SPACE);
    }
    let index = OEM_UPPER.binary_search_by_key(&unit, |(known, _)| *known).ok()?;
    OEM_UPPER.get(index).map(|(_, byte)| *byte)
}

/// 8.3 の名前 `name` の OEM のバイト (932 の設定では ASCII の名前だけ)。
///
/// # 契約
/// - 拒む: [`NAME_LIMIT`] 単位を超えるか、名前に使えない文字を含むか、[`dos_shaped`] でなければ `None`
/// - 後: 各文字の [`oem_upper`] @test(short_names_keep_their_shape) @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[must_use]
pub fn short_name(name: &[u16]) -> Option<Vec<u8>> {
    if name.len() > NAME_LIMIT {
        return None;
    }
    let bytes: Option<Vec<u8>> = name.iter().map(|unit| oem_upper(*unit)).collect();
    bytes.filter(|bytes| dos_shaped(bytes))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::short_name;

    proptest! {
        /// 英数字の名前と拡張子は、8 文字と 3 文字に収まるときだけ使えて、大文字になる。空白で終わる名前は使えない。
        #[test]
        fn short_names_keep_their_shape(base in "[a-zA-Z0-9]{1,10}", extension in proptest::option::of("[a-zA-Z0-9]{1,5}")) {
            let name = extension.as_ref().map_or(base.clone(), |extension| format!("{base}.{extension}"));
            let units: Vec<u16> = name.encode_utf16().collect();
            let fits = base.len() <= 8 && extension.is_none_or(|extension| extension.len() <= 3);
            prop_assert_eq!(short_name(&units), fits.then(|| name.to_ascii_uppercase().into_bytes()));
            let spaced: Vec<u16> = units.into_iter().chain([0x20]).collect();
            prop_assert_eq!(short_name(&spaced), None);
        }
    }
}
