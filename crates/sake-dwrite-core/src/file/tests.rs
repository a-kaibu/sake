use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::calls::*;
use super::{key_of, read_key};
use crate::fonts::{FontRow, WESTERN};
use crate::strings::tests::word;


/// 鍵は時刻と道筋を往復し、置き場所の下の道筋だけを縮め、0 で終わらない鍵と奇数の鍵は読めない。
#[test]
fn a_key_names_its_file() {
    const TIME: u64 = 0x0123_4567_89AB_CDEF;
    for (path, size) in [("C:\\WINDOWS\\FONTS\\MSGOTHIC.TTC", 36), ("D:\\OTHER.TTF", 34), ("", 10)] {
        let key = key_of(TIME, path);
        assert_eq!(key.len(), size);
        assert_eq!(read_key(&key), Some((TIME, path.encode_utf16().collect())));
        for short in [4, 8, size - 1] {
            assert_eq!(read_key(key.get(..short).unwrap_or_default()), None);
        }
    }
    let mut folder = TIME.to_le_bytes().to_vec();
    folder.extend(*b"*\0a\0\0\0b\0\0\0");
    assert_eq!(read_key(&folder), Some((TIME, "C:\\WINDOWS\\FONTS\\a".encode_utf16().collect())));
    folder.extend(*b"c\0");
    assert_eq!(read_key(&folder), None);
}

const KEY: u32 = 0x1000;
const OUT: u32 = 0x2000;

/// 読み手 1 と、ファイル 2 を持つ表。
struct Held(&'static FontRow);

impl Table for Held {
    fn file(&self, ComObject(this): ComObject) -> Option<(u32, &'static FontRow)> {
        (this == 2).then_some((KEY, self.0))
    }

    fn loader(&self, ComObject(this): ComObject) -> bool {
        this == 1
    }
}

fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn memory() -> BTreeMap<u32, u8> {
    (KEY..OUT + 0x400).map(|at| (at, 0)).collect()
}

fn files<'a>(table: &'a Held, memory: &'a mut BTreeMap<u32, u8>) -> Files<'a> {
    Files { table, guest: Guest::new(memory, process()) }
}

proptest! {
    #[test]
    fn a_key_is_read_back_from_memory(time: u64, at in any::<prop::sample::Index>()) {
        let rows: Vec<_> = WESTERN.shapes.iter().flat_map(|family| family.fonts.iter().copied()).collect();
        let row = rows[at.index(rows.len())];
        let table = Held(row);
        let mut memory = memory();
        let key = key_of(time, row.path);
        Guest::new(&mut memory, process()).write(Va::new(KEY), &key).unwrap();
        let size = DataLength(u32::try_from(key.len()).unwrap());
        let path: Vec<u16> = row.path.encode_utf16().collect();
        let length = u32::try_from(path.len()).unwrap();
        prop_assert_eq!(get_file_path_length_from_key(files(&table, &mut memory), (ComObject(1), Va::new(KEY), size, Va::new(OUT))), Ok(Answer::new(0)));
        prop_assert_eq!(word(&mut memory, OUT), length);
        prop_assert_eq!(get_file_path_from_key(files(&table, &mut memory), (ComObject(1), Va::new(KEY), size, Va::new(OUT), DataLength(length))), Ok(Answer::new(0x8007_007A)));
        prop_assert_eq!(get_file_path_from_key(files(&table, &mut memory), (ComObject(1), Va::new(KEY), size, Va::new(OUT), DataLength(length.saturating_add(1)))), Ok(Answer::new(0)));
        prop_assert_eq!(get_last_write_time_from_key(files(&table, &mut memory), (ComObject(1), Va::new(KEY), size, Va::new(OUT))), Ok(Answer::new(0)));
        prop_assert_eq!(u64::from_le_bytes(Guest::new(&mut memory, process()).read(Va::new(OUT)).unwrap()), time);
        prop_assert!(get_last_write_time_from_key(files(&table, &mut memory), (ComObject(2), Va::new(KEY), size, Va::new(OUT))).is_err());
        prop_assert_eq!(get_reference_key(files(&table, &mut memory), (ComObject(2), Va::new(OUT), Va::new(OUT + 4))), Ok(Answer::new(0)));
        prop_assert_eq!((word(&mut memory, OUT), word(&mut memory, OUT + 4)), (KEY, u32::try_from(key_of(0, row.path).len()).unwrap()));
    }
}
