//! 文字の種類と、大文字と小文字の写し (guest/ctype.golden と guest/casemap.golden)。

use sake_num::{Absent, OrAbsent as _};

include!(concat!(env!("OUT_DIR"), "/ctype_table.rs"));

/// CT_CTYPE3 の C3_NONSPACING (非スペーシング文字)。
pub const C3_NONSPACING: u16 = 0x1;

/// CT_CTYPE3 の C3_KATAKANA (片仮名)。
pub const C3_KATAKANA: u16 = 0x10;

/// CT_CTYPE3 の C3_HIRAGANA (平仮名)。
pub const C3_HIRAGANA: u16 = 0x20;

/// CT_CTYPE3 の C3_HIGHSURROGATE (上位のサロゲート)。
pub const C3_HIGHSURROGATE: u16 = 0x800;

/// CT_CTYPE3 の C3_ALPHA。
pub const C3_ALPHA: u16 = 0x8000;

/// 文字の種類の表。
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// CT_CTYPE1。
    Ctype1,
    /// CT_CTYPE2。
    Ctype2,
    /// CT_CTYPE3。
    Ctype3,
}

impl Kind {
    /// 種類の表 (始め, 終わり, 値)。
    fn table(self) -> &'static [(u16, u16, u16)] {
        match self {
            Kind::Ctype1 => &CTYPE1,
            Kind::Ctype2 => &CTYPE2,
            Kind::Ctype3 => &CTYPE3,
        }
    }

    /// 単位 `unit` の、この種類の値。
    ///
    /// # 契約
    /// - 後: `unit` を含む続きの値 @test(each_unit_has_the_value_of_its_run) @test(sake::guests ctype::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 字はどの値でも (表を引くだけ)
    #[must_use]
    pub fn of(self, unit: u16) -> u16 {
        look(self.table(), unit)
    }
}

/// 写しの向き。
#[derive(Clone, Copy, Debug)]
pub enum Case {
    /// LCMAP_LOWERCASE。
    Lower,
    /// LCMAP_UPPERCASE。
    Upper,
}

/// 値の続きの表で単位 `unit` の値。
///
/// # 契約
/// - 前: `table` は 0000 から FFFF まで隙間の無い続き (build/ctype.rs が確かめる) @caller
/// - 後: `unit` を含む続きの値 (続きが無ければ 0) @test(sake::guests ctype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
fn look(table: &[(u16, u16, u16)], unit: u16) -> u16 {
    let index = table.partition_point(|&(_, end, _)| end < unit);
    table.get(index).map(|&(_, _, value)| value).absent(Absent::PastEnd, 0)
}

/// 単位 `unit` の CT_CTYPE1 の値。
///
/// # 契約
/// - 後: 実機で測った CT_CTYPE1 の値 @test(sake::guests ctype::the_default_host_matches_windows) @test(sake::guests chartype::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn ctype1(unit: u16) -> u16 {
    look(&CTYPE1, unit)
}

/// 単位 `unit` の CT_CTYPE3 の値。
///
/// # 契約
/// - 後: 実機で測った CT_CTYPE3 の値 @test(sake::guests ctype::the_default_host_matches_windows) @test(sake::guests compcheck::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn ctype3(unit: u16) -> u16 {
    look(&CTYPE3, unit)
}

/// 単位 `unit` の写し。
///
/// # 契約
/// - 後: 実機で測った写し (変わらない単位はそのまま) @test(sake::guests casemap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn map(case: Case, unit: u16) -> u16 {
    // ASCII の写しは英字だけ (guest/casemap.golden)。文字列のほとんどなので表を引かない。
    if let Ok(byte) = u8::try_from(unit)
        && byte.is_ascii()
    {
        return u16::from(match case {
            Case::Lower => byte.to_ascii_lowercase(),
            Case::Upper => byte.to_ascii_uppercase(),
        });
    }
    let table: &[(u16, u16)] = match case {
        Case::Lower => &LOWER,
        Case::Upper => &UPPER,
    };
    table.binary_search_by_key(&unit, |&(from, _)| from).ok().and_then(|index| table.get(index)).map(|&(_, to)| to).absent(Absent::PastEnd, unit)
}

/// 単位 `unit` の小文字 (LCMAP_LOWERCASE、測った全てのロケールで同じ)。
///
/// # 契約
/// - 後: 実機で測った LCMAP_LOWERCASE の写し @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests charlower::the_default_host_matches_windows)
///
/// 篩型で絞らない: 字はどの値でも (表を引くだけ)
#[must_use]
pub fn lower(unit: u16) -> u16 {
    map(Case::Lower, unit)
}

/// 単位 `unit` の大文字 (LCMAP_UPPERCASE。ファイルの名前の照合も同じ表: NTFS は名前の単位をこの写しで
/// 大文字にして比べる。guest/namecase.golden)。
///
/// 篩型で絞らない: 単位も写しも 16 ビットの全ての値をとる
///
/// # 契約
/// - 後: 実機で測った LCMAP_UPPERCASE の写し @test(sake::guests casemap::the_default_host_matches_windows) @test(sake::guests namecase::the_default_host_matches_windows)
#[must_use]
pub fn upper(unit: u16) -> u16 {
    map(Case::Upper, unit)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Case, Kind, ctype1, ctype3, lower, map, upper};

    proptest! {
        /// 種類の表の続きは隙間も重なりも無く、各単位の値は、それを含むただ一つの続きの値。
        #[test]
        fn each_unit_has_the_value_of_its_run(unit in any::<u16>()) {
            for kind in [Kind::Ctype1, Kind::Ctype2, Kind::Ctype3] {
                let held: Vec<u16> = kind.table().iter().filter(|(start, end, _)| (*start..=*end).contains(&unit)).map(|(_, _, value)| *value).collect();
                prop_assert_eq!(held, vec![kind.of(unit)]);
            }
            prop_assert_eq!((ctype1(unit), ctype3(unit)), (Kind::Ctype1.of(unit), Kind::Ctype3.of(unit)));
        }

        /// 写した字をもう一度写しても変わらず、ASCII の写しは表を引いた答えと同じ (`map` は ASCII で表を引かない)。
        #[test]
        fn mapping_twice_changes_nothing(unit in prop_oneof![0u16..0x80, any::<u16>()]) {
            for (case, table) in [(Case::Lower, &super::LOWER[..]), (Case::Upper, &super::UPPER[..])] {
                let once = map(case, unit);
                prop_assert_eq!(map(case, once), once);
                prop_assert_eq!(table.iter().find(|(from, _)| *from == unit).map_or(unit, |(_, to)| *to), once);
            }
            prop_assert_eq!((lower(unit), upper(unit)), (map(Case::Lower, unit), map(Case::Upper, unit)));
        }
    }
}
