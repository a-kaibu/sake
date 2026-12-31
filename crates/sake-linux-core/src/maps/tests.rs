use proptest::prelude::*;

use super::*;

/// 番地ごとの表の大きさ。
const SIZE: u64 = 32;

/// 一つの操作 (忘れるか、写すか)。
fn operation() -> impl Strategy<Value = (Range<u64>, Option<Backing>)> {
    (0..SIZE, 0..SIZE, proptest::option::of((0..4u32, 0..100u64, proptest::option::of((0..3u64, any::<bool>()))))).prop_map(|(a, b, backing)| (a.min(b)..a.max(b), backing.map(|(file, offset, shown)| Backing { file, offset, shown: shown.map(|(version, writable)| Tracked { version, writable }) })))
}

proptest! {
    /// 分けた範囲と操作の列が、番地ごとの表と同じ。
    #[test]
    fn backings_match_a_table_of_every_address(operations in proptest::collection::vec(operation(), 0..20)) {
        let mut table: Vec<Option<(u32, u64)>> = vec![None; 32];
        let mut backings = Backings::default();
        for (range, backing) in operations {
            for at in range.clone() {
                let slot = &mut table[usize::try_from(at).unwrap_or(0)];
                *slot = backing.map(|backing| (backing.file, backing.offset.saturating_add(at.saturating_sub(range.start))));
            }
            match backing {
                Some(backing) => backings.set(&range, backing),
                None => backings.clear(&range),
            }
        }
        let pieces = backings.split(&(0..SIZE));
        let files: std::collections::BTreeSet<u32> = backings.files().collect();
        prop_assert_eq!(files, table.iter().flatten().map(|&(file, _)| file).collect());
        let shown: Vec<u64> = backings.shown().into_iter().flat_map(|(range, _)| range).collect();
        let wanted: Vec<u64> = pieces.iter().filter(|piece| piece.backing.is_some_and(|backing| backing.shown.is_some())).flat_map(|piece| piece.range.clone()).collect();
        prop_assert_eq!(shown, wanted);
        let mut at = 0;
        for piece in pieces {
            prop_assert_eq!(piece.range.start, at);
            prop_assert!(piece.range.end > piece.range.start);
            for inside in piece.range.clone() {
                let expected = table[usize::try_from(inside).unwrap_or(0)];
                let found = piece.backing.map(|backing| (backing.file, backing.offset.saturating_add(inside.saturating_sub(piece.range.start))));
                prop_assert_eq!(found, expected);
            }
            at = piece.range.end;
        }
        prop_assert_eq!(at, SIZE);
    }

    /// 一行は、改行で終わる一行で、空白で区切った欄を読み戻せる。
    #[test]
    fn a_line_can_be_read_back(start in 0..1u64 << 40, len in 1..1u64 << 30, offset in any::<u32>(), inode in any::<u32>(), name in "[a-z/]{0,20}") {
        let rights = Rights { read: true, write: false, execute: true, shared: false };
        let line = Line { range: start..start.saturating_add(len), rights, offset: offset.into(), device: 32, inode: inode.into(), name: name.as_bytes() }.text();
        let text = String::from_utf8(line).unwrap_or_default();
        prop_assert_eq!(text.matches('\n').count(), 1);
        let mut fields = text.split_ascii_whitespace();
        let range = format!("{start:08x}-{:08x}", start.saturating_add(len));
        prop_assert_eq!(fields.next(), Some(range.as_str()));
        prop_assert_eq!(fields.next(), Some("r-xp"));
        let offset = format!("{offset:08x}");
        prop_assert_eq!(fields.next(), Some(offset.as_str()));
        prop_assert_eq!(fields.next(), Some("00:20"));
        let inode = inode.to_string();
        prop_assert_eq!(fields.next(), Some(inode.as_str()));
        prop_assert_eq!(fields.next(), (!name.is_empty()).then_some(name.as_str()));
    }
}
