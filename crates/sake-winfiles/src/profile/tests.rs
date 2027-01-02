//! 初期化ファイルの処理の性質。中身の読み書きの規則は core の試験、Windows との照合は guest/profile.golden と
//! guest/profwrite.golden の縦断試験。

use proptest::prelude::*;
use sake_host::StorageError;
use sake_winapi::args::{Capacity, Number};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};

use super::{Next, get_int, get_string, write_string};
use crate::volume::Kind;
use crate::volume::tests::{NAME, OUT, World};
use crate::whole::{ReadWhole, Transfer, Unread};

const SECTION: u32 = 0x4_0000;
const KEY: u32 = 0x5_0000;
const VALUE: u32 = 0x6_0000;

/// ファイル名 `f.ini` と、節 `s`・鍵 `k`・値 `value` を置いた世界。
fn world(value: &str) -> World {
    let mut world = World::new("f.ini", Ok(Kind::File));
    for (at, text) in [(NAME, "f.ini"), (SECTION, "s"), (KEY, "k"), (VALUE, value)] {
        world.memory.extend((at..).zip(text.bytes().chain([0])));
    }
    world
}

fn asked(step: Result<Step<Transfer, Next>, Halt>) -> (Transfer, Next) {
    match step {
        Ok(Step::Ask(ask, next)) => (ask, next),
        other => panic!("頼まない: {other:?}"),
    }
}

proptest! {
    #[test]
    fn a_number_is_answered_from_the_file(number in any::<u32>(), default in any::<u32>()) {
        let mut world = world("");
        let (ask, next) = asked(get_int(&mut world, Encoding::Ansi, (Va::new(SECTION), Va::new(KEY), Number(default), Va::new(NAME))));
        let read_first = matches!(ask, Transfer::Read(ReadWhole { .. }));
        prop_assert!(read_first);
        let data = format!("[s]\r\nk={number}\r\n").into_bytes();
        let read = super::resumed(&mut world, next.clone(), Ok(data));
        prop_assert_eq!(read, Ok(Step::Done(Answer::fail(WinError::SUCCESS, number))));
        let missing = super::resumed(&mut world, next, Err(Unread::Missing));
        prop_assert_eq!(missing, Ok(Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, default))));
    }

    #[test]
    fn a_text_is_written_into_the_buffer(value in "[a-z]{1,12}", size in 1_u32..20) {
        let mut world = world("");
        let args = (Va::new(SECTION), Va::new(KEY), Va::new(0), Va::new(OUT), Capacity(size), Va::new(NAME));
        let (_, next) = asked(get_string(&mut world, Encoding::Ansi, args));
        let data = format!("[s]\r\nk={value}\r\n").into_bytes();
        let len = u32::try_from(value.len()).unwrap();
        let kept = len.min(size.saturating_sub(1));
        let error = if len < size.saturating_sub(1) { WinError::SUCCESS } else { WinError::MORE_DATA };
        prop_assert_eq!(super::resumed(&mut world, next, Ok(data)), Ok(Step::Done(Answer::fail(error, kept))));
        prop_assert_eq!(world.memory.get(&OUT.saturating_add(kept)), Some(&0));
    }

    #[test]
    fn a_wide_call_reads_wide_names_and_writes_wide_text(value in "[a-z]{1,8}") {
        let mut world = world("");
        for (at, text) in [(NAME, "f.ini"), (SECTION, "s"), (KEY, "k")] {
            world.memory.extend((at..).zip(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)));
        }
        let args = (Va::new(SECTION), Va::new(KEY), Va::new(0), Va::new(OUT), Capacity(32), Va::new(NAME));
        let (_, next) = asked(get_string(&mut world, Encoding::Wide, args));
        let data = format!("[s]\r\nk={value}\r\n").into_bytes();
        let len = u32::try_from(value.len()).unwrap();
        prop_assert_eq!(super::resumed(&mut world, next, Ok(data)), Ok(Step::Done(Answer::fail(WinError::SUCCESS, len))));
        let written: Vec<u8> = (OUT..).take(value.len().saturating_mul(2)).filter_map(|at| world.memory.get(&at).copied()).collect();
        prop_assert_eq!(written, value.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
    }

    #[test]
    fn a_write_stores_the_edited_contents(value in "[a-z]{1,12}", there in any::<bool>()) {
        let mut world = world(&value);
        let (_, next) = asked(write_string(&mut world, Encoding::Ansi, (Va::new(SECTION), Va::new(KEY), Va::new(VALUE), Va::new(NAME))));
        let read = if there { Ok(b"[s]\r\nk=old\r\n".to_vec()) } else { Err(Unread::Missing) };
        let (ask, next) = asked(super::resumed(&mut world, next, read));
        let Transfer::Store(store) = ask else { panic!("書かない") };
        prop_assert_eq!(store.data, format!("[s]\r\nk={value}\r\n").into_bytes());
        prop_assert_eq!(next.clone(), Next::Stored);
        prop_assert_eq!(super::resumed(&mut world, next, Ok(Vec::new())), Ok(Step::Done(Answer::new(1))));
    }

    #[test]
    fn an_unopenable_file_stops_the_write(value in "[a-z]{1,12}") {
        let mut world = world(&value);
        world.storage = Err(StorageError::AccessDenied);
        let (_, next) = asked(write_string(&mut world, Encoding::Ansi, (Va::new(SECTION), Va::new(KEY), Va::new(VALUE), Va::new(NAME))));
        prop_assert!(matches!(super::resumed(&mut world, next, Err(Unread::Empty)), Err(Halt::Refused(_))));
    }

    #[test]
    fn nothing_to_write_does_not_touch_the_file(name in any::<u32>()) {
        let mut world = world("");
        let step = write_string(&mut world, Encoding::Ansi, (Va::new(0), Va::new(0), Va::new(0), Va::new(name)));
        prop_assert_eq!(step, Ok(Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, 0))));
    }
}
