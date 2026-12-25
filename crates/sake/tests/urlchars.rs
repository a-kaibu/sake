//! URL の関数の文字の格子 (guest/urlcharsw.c) の、Windows 実機の出力の形を確かめる (規則との照合は crate の
//! win/shlwapi/url/tests.rs)。

#[cfg(test)]
mod shape {
    use std::collections::{BTreeMap, BTreeSet};

    use sake_testkit::URLCHARSW_GOLDEN;

    /// ゲストの型紙の表 (`SHAPES`)。
    const GUEST: &str = include_str!("../../../guest/urlchars.h");

    /// ゲストの型紙の名前。
    fn shapes() -> BTreeSet<&'static str> {
        let (_, table) = GUEST.split_once("static const Shape SHAPES[] = {").expect("型紙の表がある");
        let (table, _) = table.split_once("};").expect("表が閉じる");
        table.lines().filter_map(|line| line.trim().strip_prefix("{\"")?.split('"').next()).collect()
    }

    /// 範囲の端の 16 進。
    fn unit(text: &str) -> u32 {
        u32::from_str_radix(text.strip_prefix("0x").expect("0x で始まる"), 16).expect("16 進")
    }

    /// ゲストのどの型紙も golden にあり、1 から 0xFFFF の全ての単位を隙間も重なりも無く一度ずつ測っている。
    #[test]
    fn every_unit_is_measured_once_in_each_shape() {
        let text = std::str::from_utf8(URLCHARSW_GOLDEN).expect("ASCII");
        let mut ends: BTreeMap<&str, u32> = BTreeMap::new();
        for line in text.lines() {
            let Some((name, rest)) = line.split_once(" 0x") else { continue };
            let (range, _) = rest.split_once('=').expect("= がある");
            let (first, last) = range.split_once('-').expect("範囲");
            let end = ends.entry(name).or_default();
            assert_eq!(unit(&format!("0x{first}")), *end + 1, "{name}");
            *end = unit(last);
        }
        assert_eq!(ends.keys().copied().collect::<BTreeSet<_>>(), shapes());
        assert!(ends.values().all(|&end| end == 0xFFFF), "{ends:?}");
    }
}
