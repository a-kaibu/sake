//! WMF の読み方の性質。

use proptest::prelude::*;

use super::*;

/// 見出しと、終わりまでのレコードの列のバイト。
fn file(records: &[(u16, Vec<u16>)]) -> Vec<u8> {
    let mut words = vec![1, 9, 0x0300, 0, 0, 2, 0, 0, 0];
    for (function, args) in records.iter().chain([&(0, Vec::new())]) {
        let size = u32::try_from(args.len()).unwrap_or(0).saturating_add(3);
        let [a, b, c, d] = size.to_le_bytes();
        words.extend([u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]), *function]);
        words.extend(args);
    }
    words.into_iter().flat_map(u16::to_le_bytes).collect()
}

proptest! {
    #[test]
    fn any_bytes_are_read_or_refused(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
        let read_once = read(&bytes);
        prop_assert_eq!(read(&bytes), read_once);
    }

    #[test]
    fn a_polyline_keeps_its_points(points in proptest::collection::vec((any::<i16>(), any::<i16>()), 0..8)) {
        let mut args = vec![u16::try_from(points.len()).unwrap_or(0)];
        args.extend(points.iter().flat_map(|&(x, y)| [x.cast_unsigned(), y.cast_unsigned()]));
        let wanted: Vec<_> = points.into_iter().map(|(x, y)| Point { x, y }).collect();
        let program = read(&file(&[(0x0325, args)]));
        prop_assert_eq!(program, Some(Program { objects: 2, steps: vec![Step::Apply(Command::Polyline(wanted))] }));
    }

    #[test]
    fn a_first_record_past_the_end_is_broken(length in 10..100_u32) {
        let mut bytes = file(&[]);
        bytes.truncate(18);
        bytes.extend(length.to_le_bytes());
        bytes.extend([0, 0]);
        prop_assert!(starts_broken(&bytes));
        prop_assert!(!starts_broken(&file(&[])));
    }

    #[test]
    fn a_cut_file_is_refused(cut in 1..20_usize) {
        let whole = file(&[(0x020B, vec![1, 2])]);
        let kept = whole.len().saturating_sub(cut);
        prop_assert_eq!(read(whole.get(..kept).unwrap_or(&[])), None);
    }
}
