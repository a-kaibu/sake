//! 名前の表の性質。

use super::*;

/// (platform, encoding, language, 名前の番号, 綴り) の名前表。
fn name_table(records: &[(bool, u16, u16, Vec<u16>)]) -> Vec<u8> {
    let count = u16::try_from(records.len()).unwrap();
    let storage = count.strict_mul(12).strict_add(6);
    let (mut head, mut strings) = (vec![0_u16, count, storage], Vec::new());
    for (windows, language, id, units) in records {
        let platform = if *windows { [3, 1] } else { [1, 0] };
        head.extend(platform);
        head.extend([*language, *id, u16::try_from(units.len().strict_mul(2)).unwrap(), u16::try_from(strings.len()).unwrap()]);
        strings.extend(units.iter().flat_map(|unit| unit.to_be_bytes()));
    }
    head.iter().flat_map(|word| word.to_be_bytes()).chain(strings).collect()
}

/// 名前表の行。
fn any_records() -> impl Strategy<Value = Vec<(bool, u16, u16, Vec<u16>)>> {
    proptest::collection::vec((any::<bool>(), prop_oneof![Just(0x409_u16), Just(0x411), Just(0x40C)], 0..4_u16, proptest::collection::vec(0x41..0x5A_u16, 0..4)), 0..8)
}

proptest! {
    /// 名前表からは、Windows の Unicode の行のうち、頼んだ番号のものだけが、表の順に出る。
    #[test]
    fn spellings_are_the_windows_records_of_the_range(records in any_records(), id in 0..4_u16) {
        let table = name_table(&records);
        let found: Vec<_> = spellings(Reader { bytes: &table }, id..=id).unwrap().into_iter().map(|spelling| (spelling.language, spelling.units)).collect();
        let expected: Vec<_> = records.iter().filter(|(windows, _, known, _)| *windows && *known == id).map(|(_, language, _, units)| (*language, units.clone())).collect();
        prop_assert_eq!(found, expected);
    }

    /// 家族の名前は、番号 1 の綴りを重ねずに並べ、日本語が無ければ英語と同じ。
    #[test]
    fn family_names_are_each_listed_once(records in any_records()) {
        let table = name_table(&records);
        let Some(names) = family_names(Reader { bytes: &table }) else { return Ok(()) };
        let family: Vec<_> = records.iter().filter(|(windows, _, id, _)| *windows && *id == 1).collect();
        prop_assert!(family.iter().all(|(_, _, _, units)| names.every.contains(units)));
        prop_assert!(names.every.iter().enumerate().all(|(at, name)| !names.every[..at].contains(name)));
        if family.iter().all(|(_, language, _, _)| *language != 0x411) {
            prop_assert_eq!(names.japanese, names.english);
        }
    }
}
