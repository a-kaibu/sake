//! 1252 の表: UTF-16 の一文字と 1252 のバイトの対応と、似た文字への置き換えと、付いた記号の分け方。

use sake_num::{Absent, OrAbsent as _};

use super::Encoded;

/// 1252 の 0x80 から 0x9F のバイトと、その文字 (Windows の表の、文字のある 27 個)。
const WESTERN_HIGH: [(u16, u8); 27] = [
    (0x20AC, 0x80), (0x201A, 0x82), (0x0192, 0x83), (0x201E, 0x84), (0x2026, 0x85), (0x2020, 0x86), (0x2021, 0x87),
    (0x02C6, 0x88), (0x2030, 0x89), (0x0160, 0x8A), (0x2039, 0x8B), (0x0152, 0x8C), (0x017D, 0x8E), (0x2018, 0x91),
    (0x2019, 0x92), (0x201C, 0x93), (0x201D, 0x94), (0x2022, 0x95), (0x2013, 0x96), (0x2014, 0x97), (0x02DC, 0x98),
    (0x2122, 0x99), (0x0161, 0x9A), (0x203A, 0x9B), (0x0153, 0x9C), (0x017E, 0x9E), (0x0178, 0x9F),
];

/// 1252 の 0x80 から 0x9F の文字を、バイトの順に並べた表 ([`WESTERN_HIGH`] から作る。表に文字の無いバイトは同じ値)。
const WESTERN_UNITS: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x008D, 0x017D, 0x008F,
    0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

/// UTF-16 の一文字の、1252 のバイト (表のそのままの対応だけ。最も近い文字への置き換えはしない)。
///
/// # 契約
/// - 拒む: 1252 の表に無い文字 (U+0080 から U+009F の、下の五つでない制御文字と、表の外の文字) は `None`
/// - 後: ASCII と U+00A0 から U+00FF と、バイトに文字の無い U+0081・U+008D・U+008F・U+0090・U+009D はそのままの値、表の 27 文字は 0x80 から 0x9F のバイト ([`western_unit`] の逆) @kani(codepage_western_round_trip) @test(sake::guests loadstr::the_default_host_matches_windows) @test(sake::guests urlchars::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
pub fn western(unit: u16) -> Option<u8> {
    match unit {
        0..=0x7F | 0x81 | 0x8D | 0x8F | 0x90 | 0x9D | 0xA0..=0xFF => u8::try_from(unit).ok(),
        _ => WESTERN_HIGH.iter().find(|(wide, _)| *wide == unit).map(|(_, byte)| *byte),
    }
}

include!(concat!(env!("OUT_DIR"), "/bestfit_table.rs"));

/// UTF-16 の一文字の、似た文字への置き換えもする 1252 のバイト (WideCharToMultiByte の既定の変換)。サロゲートは、組でも一つでも、単位ごとに `?`。
///
/// # 契約
/// - 後: ASCII はそのまま、他は測ったバイト、測って `?` だったものは `?` (guest/bestfit.golden) @test(western_fit_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows) @test(sake::guests menuwide::the_default_host_matches_windows) @test(sake::guests accelmake::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn western_fit(unit: u16) -> u8 {
    match u8::try_from(unit) {
        Ok(byte) if byte.is_ascii() => byte,
        _ => WESTERN_BEST_FIT.binary_search_by_key(&unit, |(wide, _)| *wide).ok().and_then(|at| WESTERN_BEST_FIT.get(at)).map(|(_, byte)| *byte).absent(Absent::PastEnd, b'?'),
    }
}

/// 1252 のバイトの、UTF-16 の一文字 (表の 27 個の他は同じ値。表に文字の無い 0x81・0x8D・0x8F・0x90・0x9D も同じ値)。
///
/// # 契約
/// - 後: 表の 27 個は表の文字、他はバイトと同じ値 @test(sake::guests charlower::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
pub fn western_unit(byte: u8) -> u16 {
    // 一バイトごとに呼ばれるので、表を探さず位置で引く。
    match byte.checked_sub(0x80).and_then(|at| WESTERN_UNITS.get(usize::from(at))) {
        Some(&unit) => unit,
        None => u16::from(byte),
    }
}

/// UTF-16 の一文字の、WideCharToMultiByte(1252) の変換。似た文字へ置き換えるのは `best_fit` のときだけ。
///
/// # 契約
/// - 後: 表の文字 ([`western`]) と、置き換えるなら似た文字 ([`western_fit`]) はそのバイト、他 (バイトに文字のある範囲の制御文字と代用の単位も) は既定の文字 @test(sake::guests western::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn encode(unit: u16, best_fit: bool) -> Encoded {
    match western(unit) {
        Some(byte) => Encoded::One(byte),
        // `?` は似た文字の無い単位の答えで、似た文字が `?` になる単位は無い (guest/bestfit.golden)。
        None => match western_fit(unit) {
            byte if best_fit && byte != b'?' => Encoded::One(byte),
            _ => Encoded::Default,
        },
    }
}

/// MB_COMPOSITE が二つに分ける 1252 の文字と、分けた基底の文字と記号 (guest/western.golden の `every` の旗 2)。
const PARTS: [(u16, [u16; 2]); 60] = [
    (0x00C0, [0x0041, 0x0300]), (0x00C1, [0x0041, 0x0301]), (0x00C2, [0x0041, 0x0302]), (0x00C3, [0x0041, 0x0303]), (0x00C4, [0x0041, 0x0308]),
    (0x00C5, [0x0041, 0x030A]), (0x00C7, [0x0043, 0x0327]), (0x00C8, [0x0045, 0x0300]), (0x00C9, [0x0045, 0x0301]), (0x00CA, [0x0045, 0x0302]),
    (0x00CB, [0x0045, 0x0308]), (0x00CC, [0x0049, 0x0300]), (0x00CD, [0x0049, 0x0301]), (0x00CE, [0x0049, 0x0302]), (0x00CF, [0x0049, 0x0308]),
    (0x00D1, [0x004E, 0x0303]), (0x00D2, [0x004F, 0x0300]), (0x00D3, [0x004F, 0x0301]), (0x00D4, [0x004F, 0x0302]), (0x00D5, [0x004F, 0x0303]),
    (0x00D6, [0x004F, 0x0308]), (0x00D8, [0x004F, 0x0338]), (0x00D9, [0x0055, 0x0300]), (0x00DA, [0x0055, 0x0301]), (0x00DB, [0x0055, 0x0302]),
    (0x00DC, [0x0055, 0x0308]), (0x00DD, [0x0059, 0x0301]), (0x00E0, [0x0061, 0x0300]), (0x00E1, [0x0061, 0x0301]), (0x00E2, [0x0061, 0x0302]),
    (0x00E3, [0x0061, 0x0303]), (0x00E4, [0x0061, 0x0308]), (0x00E5, [0x0061, 0x030A]), (0x00E7, [0x0063, 0x0327]), (0x00E8, [0x0065, 0x0300]),
    (0x00E9, [0x0065, 0x0301]), (0x00EA, [0x0065, 0x0302]), (0x00EB, [0x0065, 0x0308]), (0x00EC, [0x0069, 0x0300]), (0x00ED, [0x0069, 0x0301]),
    (0x00EE, [0x0069, 0x0302]), (0x00EF, [0x0069, 0x0308]), (0x00F1, [0x006E, 0x0303]), (0x00F2, [0x006F, 0x0300]), (0x00F3, [0x006F, 0x0301]),
    (0x00F4, [0x006F, 0x0302]), (0x00F5, [0x006F, 0x0303]), (0x00F6, [0x006F, 0x0308]), (0x00F8, [0x006F, 0x0338]), (0x00F9, [0x0075, 0x0300]),
    (0x00FA, [0x0075, 0x0301]), (0x00FB, [0x0075, 0x0302]), (0x00FC, [0x0075, 0x0308]), (0x00FD, [0x0079, 0x0301]), (0x00FF, [0x0079, 0x0308]),
    (0x0160, [0x0053, 0x030C]), (0x0161, [0x0073, 0x030C]), (0x0178, [0x0059, 0x0308]), (0x017D, [0x005A, 0x030C]), (0x017E, [0x007A, 0x030C]),
];

/// 1252 の文字 `unit` を MB_COMPOSITE で分けた、基底の文字と記号。
///
/// # 契約
/// - 拒む: 分けない文字は `None`
/// - 後: 60 個の文字の、基底の文字と記号 @test(sake::guests western::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn decompose(unit: u16) -> Option<[u16; 2]> {
    PARTS.binary_search_by_key(&unit, |(key, _)| *key).ok().and_then(|at| PARTS.get(at)).map(|(_, parts)| *parts)
}

#[cfg(test)]
mod tests {
    /// 位置で引く表は、対応の表と同じ: 表の文字はそのバイトの位置にあり、他の位置はバイトと同じ値。
    #[test]
    fn units_by_position_are_the_table() {
        for byte in 0..=u8::MAX {
            let listed = super::WESTERN_HIGH.iter().find(|(_, high)| *high == byte).map(|(unit, _)| *unit);
            assert_eq!(super::western_unit(byte), listed.unwrap_or(u16::from(byte)), "{byte:#04x}");
        }
    }

    /// 1252 の似た文字: 表の文字はそのまま、表に無い文字は測った文字か `?`。
    #[test]
    fn western_fit_matches_windows() {
        for (unit, byte) in [(0x41, b'A'), (0xE9, 0xE9), (0x20AC, 0x80), (0x0100, b'A'), (0xFF41, b'a'), (0x3042, b'?'), (0x80, b'?'), (0x81, 0x81), (0xD800, b'?'), (0xDFFF, b'?')] {
            assert_eq!(super::western_fit(unit), byte, "{unit:#06x}");
        }
        for (unit, byte) in super::WESTERN_HIGH {
            assert_eq!(super::western_fit(unit), byte);
        }
    }
}
