//! 1252 の表: UTF-16 の一文字と 1252 のバイトの対応と、似た文字への置き換え。

/// 1252 の 0x80 から 0x9F のバイトと、その文字 (Windows の表の、文字のある 27 個)。
const WESTERN_HIGH: [(u16, u8); 27] = [
    (0x20AC, 0x80), (0x201A, 0x82), (0x0192, 0x83), (0x201E, 0x84), (0x2026, 0x85), (0x2020, 0x86), (0x2021, 0x87),
    (0x02C6, 0x88), (0x2030, 0x89), (0x0160, 0x8A), (0x2039, 0x8B), (0x0152, 0x8C), (0x017D, 0x8E), (0x2018, 0x91),
    (0x2019, 0x92), (0x201C, 0x93), (0x201D, 0x94), (0x2022, 0x95), (0x2013, 0x96), (0x2014, 0x97), (0x02DC, 0x98),
    (0x2122, 0x99), (0x0161, 0x9A), (0x203A, 0x9B), (0x0153, 0x9C), (0x017E, 0x9E), (0x0178, 0x9F),
];

/// UTF-16 の一文字の、1252 のバイト (表のそのままの対応だけ。最も近い文字への置き換えはしない)。
///
/// # 契約
/// - 拒む: 1252 の表に無い文字 (U+0080 から U+009F の、下の五つでない制御文字と、表の外の文字) は `None`
/// - 後: ASCII と U+00A0 から U+00FF と、バイトに文字の無い U+0081・U+008D・U+008F・U+0090・U+009D はそのままの値、表の 27 文字は 0x80 から 0x9F のバイト ([`western_unit`] の逆) @kani(codepage_western_round_trip) @test(sake::guests loadstr::the_default_host_matches_windows) @test(sake::guests urlchars::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
pub(crate) fn western(unit: u16) -> Option<u8> {
    match unit {
        0..=0x7F | 0x81 | 0x8D | 0x8F | 0x90 | 0x9D | 0xA0..=0xFF => u8::try_from(unit).ok(),
        _ => WESTERN_HIGH.iter().find(|(wide, _)| *wide == unit).map(|(_, byte)| *byte),
    }
}

include!(concat!(env!("OUT_DIR"), "/bestfit_table.rs"));

/// UTF-16 の一文字の、似た文字への置き換えもする 1252 のバイト (WideCharToMultiByte の既定の変換)。
///
/// # 契約
/// - 拒む: 組になって一文字を表すサロゲート (Windows で測っていない) は `None`
/// - 後: 表の文字は [`western`]、似た文字のあるものはそのバイト (guest/bestfit.golden)、他は `?` @test(western_fit_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u16) -> Option<u8>)]
pub(crate) fn western_fit(unit: u16) -> Option<u8> {
    match unit {
        0..=0x7F | 0xA0..=0xFF | 0xD800..=0xDFFF => western(unit),
        _ => Some(WESTERN_BEST_FIT.binary_search_by_key(&unit, |(wide, _)| *wide).ok().and_then(|at| WESTERN_BEST_FIT.get(at)).map_or(b'?', |(_, byte)| *byte)),
    }
}

/// 1252 のバイトの、UTF-16 の一文字 (表の 27 個の他は同じ値。表に文字の無い 0x81・0x8D・0x8F・0x90・0x9D も同じ値)。
///
/// # 契約
/// - 後: 表の 27 個は表の文字、他はバイトと同じ値 @test(sake::guests charlower::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u8) -> u16)]
pub(crate) fn western_unit(byte: u8) -> u16 {
    // 閉包で選ぶ繰り返し (`find`) の後の組の型紙は Flux が扱いにくいので、`for` で読む。
    for &(unit, high) in &WESTERN_HIGH {
        if high == byte {
            return unit;
        }
    }
    u16::from(byte)
}

#[cfg(test)]
mod tests {
    /// 1252 の似た文字: 表の文字はそのまま、表に無い文字は測った文字か `?`、測っていない単位は拒む。
    #[test]
    fn western_fit_matches_windows() {
        for (unit, byte) in [(0x41, Some(b'A')), (0xE9, Some(0xE9)), (0x20AC, Some(0x80)), (0x0100, Some(b'A')), (0xFF41, Some(b'a')), (0x3042, Some(b'?')), (0x80, Some(b'?')), (0x81, Some(0x81)), (0x90, Some(0x90)), (0x9F, Some(b'?')), (0xD800, None), (0xDFFF, None)] {
            assert_eq!(super::western_fit(unit), byte, "{unit:#06x}");
        }
        for (unit, byte) in super::WESTERN_HIGH {
            assert_eq!(super::western_fit(unit), Some(byte));
        }
    }
}
