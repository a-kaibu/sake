use crate::common::Query;
use proptest::prelude::*;

use sake_raster::geom::{Point, Rect};

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};

use super::{D3D_OK, Dirty, Identifier, MOREDATA, PARTS, Unsized, early_answer, identified, sized};

/// 二つの文字列と、旗の違う行。
const KNOWN: [Identifier<2>; 3] = [
    Identifier { flags: 0, texts: ["driver", "device"], words: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] },
    Identifier { flags: 2, texts: ["", "x"], words: [0; 10] },
    Identifier { flags: 0, texts: ["later", "row"], words: [9; 10] },
];

proptest! {
    /// 要る大きさは、答えより先に `size` へ書く。
    #[test]
    fn the_needed_size_is_written_first(data in prop_oneof![Just(0u32), 1u32..8], room in 0u32..8, len in 0u32..8) {
        let mut env: BTreeMap<u32, u8> = (0x1000u32..).zip(room.to_le_bytes()).collect();
        let mut guest = Guest::new(&mut env, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        let size = Va::new(0x1000);
        prop_assert_eq!(sized(&mut guest, (Va::new(data), size), len), Ok(early_answer(Query { data, room, len })));
        prop_assert_eq!(guest.read(size).map(u32::from_le_bytes), Ok(len));
        prop_assert_eq!(sized(&mut guest, (Va::new(data), Va::new(8)), len), Err(Unsized::Unreadable));
    }

    /// 書くのは、出力先があり大きさが足りるときだけ。
    #[test]
    fn data_is_written_only_into_enough_room(data in prop_oneof![Just(0u32), any::<u32>()], room in 0u32..8, len in 0u32..8) {
        let answer = early_answer(Query { data, room, len });
        prop_assert_eq!(answer.is_none(), data != 0 && len <= room);
        let wanted = if data == 0 { D3D_OK } else { MOREDATA };
        prop_assert_eq!(answer.unwrap_or(wanted), wanted);
    }

    /// 識別は、同じ旗の初めの行の、512 バイトおきの文字列と終わりに詰めた語。
    #[test]
    fn an_identifier_is_its_first_row(flags in 0u32..4) {
        let row = KNOWN.iter().find(|row| row.flags == flags);
        let made: Option<[u8; 1100]> = identified(&KNOWN, flags);
        prop_assert_eq!(made.is_some(), row.is_some());
        if let (Some(made), Some(row)) = (made, row) {
            for (at, text) in row.texts.iter().enumerate() {
                let field = &made[at << 9..];
                prop_assert_eq!(&field[..text.len()], text.as_bytes());
                prop_assert!(field[text.len()..500].iter().all(|byte| *byte == 0) || at == 1);
            }
            let words: Vec<u32> = made[1060..].as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
            prop_assert_eq!(words.as_slice(), &row.words[..]);
        }
        // 文字列の場所と語が入らない大きさには作らない。
        prop_assert_eq!(identified::<2, 40>(&KNOWN, flags), None);
    }
}

/// 六つまでは足した矩形の画素の和、七つ目からは全体。
#[test]
fn added_rectangles_cover_their_union_until_there_are_too_many() {
    const SIDE: u32 = 8;
    let bounds = Rect { left: 0, top: 0, right: SIDE, bottom: SIDE };
    let given = [(0, 0, 2, 2), (1, 1, 4, 3), (0, 0, 2, 2), (5, 0, 6, 8), (7, 7, 8, 8), (0, 6, 3, 7), (2, 2, 3, 3), (4, 4, 5, 5)].map(|(left, top, right, bottom)| Rect { left, top, right, bottom });
    let mut dirty = Dirty::all(given[0]);
    for index in 0..given.len() - 1 {
        dirty.add(bounds, given[index + 1]);
        let parts = dirty.parts();
        for y in 0..SIDE {
            for x in 0..SIDE {
                let union = given.iter().take(index + 2).any(|part| part.contains(Point { x, y }));
                assert_eq!(parts.iter().any(|part| part.contains(Point { x, y })), union || index + 1 >= PARTS, "{index} ({x},{y})");
            }
        }
    }
    assert!(!dirty.take().is_empty() && dirty.take().is_empty());
}
