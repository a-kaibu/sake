//! 探す名前の形の見分け方。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};

use crate::path::{COLON, DOT, SPACE, separator};

/// 名前 `name` が、探すディレクトリの並びを使わずに所を決めているか。
///
/// # 契約
/// - 後: `:` の次が区切りの名前か、区切りで始まるか、始めの部分が `.` か `..` で後に区切りが続けば真 @test(placed_names_are_not_searched) @kani(searched_name_shapes)
pub(super) fn placed(name: &[u16]) -> bool {
    let cut = |at: usize| name.get(at).is_some_and(|unit| separator(*unit));
    let dots = name.iter().take_while(|unit| **unit == DOT).count();
    (name.get(1) == Some(&COLON) && cut(2)) || (dots <= 2 && cut(dots))
}

/// 名前 `name` に空白の他の文字が無いか。
///
/// # 契約
/// - 後: 空か、全ての単位が空白なら真 @test(blank_names_are_refused) @kani(searched_name_shapes)
pub(super) fn blank(name: &[u16]) -> bool {
    name.iter().all(|unit| *unit == SPACE)
}

/// 名前 `name` の最後の部分に点が無いか (拡張子を足すか)。
///
/// # 契約
/// - 後: 最後の区切りの後ろに `.` が無ければ真 @test(extensions_join_undotted_names) @kani(searched_name_shapes)
pub(super) fn undotted(name: &[u16]) -> bool {
    !name.rsplit(|unit| separator(*unit)).next().absent_default(Absent::Empty).contains(&DOT)
}

/// 道筋 `name` から、最後の部分の終わりに続く点と空白を除いたもの (完全な名前にするときに Windows が捨てる)。
///
/// # 契約
/// - 後: 終わりの空白を除き、最後の部分が `.` か `..` ならそれまで、他は終わりの点と空白を全て除いたもの (点だけの部分は消え、区切りか空で終わる) @test(extensions_join_undotted_names) @kani(searched_name_shapes)
pub(super) fn trimmed(name: &[u16]) -> &[u16] {
    let mut rest = name;
    while let Some((&SPACE, shorter)) = rest.split_last() {
        rest = shorter;
    }
    if dots_only(rest) {
        return rest;
    }
    while let Some((&(SPACE | DOT), shorter)) = rest.split_last() {
        rest = shorter;
    }
    rest
}

/// 道筋 `name` の最後の部分が `.` か `..` か。
///
/// # 契約
/// - 後: 最後の区切りの後ろが `.` か `..` なら真 @test(extensions_join_undotted_names) @kani(searched_name_shapes)
pub(super) fn dots_only(name: &[u16]) -> bool {
    let last = name.rsplit(|unit| separator(*unit)).next().absent_default(Absent::Empty);
    last == [DOT] || last == [DOT, DOT]
}

/// 探す所 `place` の、終わりの点を一つ捨てた道筋 (後に区切りと名前が続くので、途中の部分として読む)。
///
/// # 契約
/// - 拒む: 最後の部分が空白で終わるか、点を一つ捨てても点か空白で終われば `None` (その名前のディレクトリは無い)
/// - 後: 最後の部分が `.` か `..` か、点で終わらなければそのまま、他は終わりの点を一つ除いたもの @test(listed_places_lose_one_dot) @test(sake::guests searchpath::the_default_host_matches_windows)
pub(super) fn place_dir(place: &[u16]) -> Option<&[u16]> {
    if dots_only(place) {
        return Some(place);
    }
    let kept = place.strip_suffix(&[DOT]).absent(Absent::NotFound, place);
    (!matches!(kept.last(), Some(&(DOT | SPACE)))).then_some(kept)
}

#[cfg(test)]
mod tests {
    use super::{blank, place_dir, placed, trimmed, undotted};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn placed_names_are_not_searched() {
        for name in ["C:\\a", "c:/", "\\a", "/a", ".\\a", "..\\a", "../a"] {
            assert!(placed(&units(name)), "{name:?}");
        }
        for name in ["a", "a\\b", ".a", "..a\\b", "", ".", "..", "...\\a", "c:a"] {
            assert!(!placed(&units(name)), "{name:?}");
        }
    }

    #[test]
    fn blank_names_are_refused() {
        for (name, empty) in [("", true), (" ", true), ("   ", true), (" a", false), (".", false), ("\t", false)] {
            assert_eq!(blank(&units(name)), empty, "{name:?}");
        }
    }

    #[test]
    fn listed_places_lose_one_dot() {
        for (place, kept) in [("a", Some("a")), ("a.", Some("a")), ("a..", None), ("a ", None), ("a .", None), (". ", None), (".", Some(".")), ("a\\..", Some("a\\..")), ("a\\", Some("a\\"))] {
            assert_eq!(place_dir(&units(place)).map(<[u16]>::to_vec), kept.map(units), "{place:?}");
        }
    }

    #[test]
    fn extensions_join_undotted_names() {
        for (name, plain) in [("ab", true), ("ab.", false), ("a.b\\c", true), ("a.b/c", true), ("c\\a.b", false), ("", true)] {
            assert_eq!(undotted(&units(name)), plain, "{name:?}");
        }
        assert_eq!(trimmed(&units(" a b  ")), units(" a b"));
        for (name, kept) in [("  ", ""), ("a. .", "a"), (".", "."), (". ", "."), ("a\\..", "a\\.."), ("a\\...", "a\\"), ("...", ""), (". .", ""), ("a\\", "a\\")] {
            assert_eq!(trimmed(&units(name)), units(kept), "{name:?}");
        }
    }
}
