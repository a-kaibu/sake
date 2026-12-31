use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Flags, SeekOrigin};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{LargeInteger, StatStgAt, WordOut};
use sake_winapi::word::Word;

use super::calls::{HStreams, Seek, get_hglobal_from_stream, seek, seek_stream, stat};
use super::table::{Dropped, Shared, Streams, Twins};
use super::transfer::{Room, Stretch, fill, pass, peek, room_of};
use super::want::Held;
use crate::flow::Spot;
use crate::stat::status_words;

/// 書き戻し先。
const OUT: u32 = 0x200;

/// 0 で埋めた 128 バイトのメモリ。
fn memory() -> BTreeMap<u32, u8> {
    (OUT..OUT + 128).map(|at| (at, 0)).collect()
}

const CONTENT: Shared = Shared { memory: 0x1000, delete: true, size: 16 };

/// 位置 0 の流れ一つの表。
fn one() -> Streams {
    let mut streams = Streams::default();
    streams.open(8, CONTENT).unwrap();
    streams
}

#[test]
fn a_stream_is_shared_until_every_holder_leaves() {
    let mut streams = one();
    assert!(streams.contains(8));
    streams.split(Twins { from: 8, twin: 9 }).unwrap();
    assert_eq!(streams.retain(8).unwrap(), 2);
    streams.move_to(9, Spot::At(3)).unwrap();
    let (view, content) = streams.found(9).unwrap();
    assert_eq!((view.at.known(), content), (Some(3), CONTENT));
    streams.replace(view.shared, Shared { size: 32, ..content }).unwrap();
    assert_eq!(streams.found(8).unwrap().1.size, 32);
    assert_eq!(streams.release(8).unwrap(), Dropped::Kept(1));
    assert_eq!(streams.release(8).unwrap(), Dropped::Stream);
    assert!(!streams.contains(8) && streams.found(8).is_err());
    assert_eq!(streams.release(9).unwrap(), Dropped::Content(Shared { size: 32, ..CONTENT }));
}

#[test]
fn only_a_counted_place_is_answered() {
    let mut streams = one();
    streams.move_to(8, Spot::Adrift(1)).unwrap();
    assert!(streams.found(8).unwrap().0.at().is_err());
}

#[test]
fn only_the_stream_faces_answer() {
    use super::calls::{IID_ISEQUENTIAL_STREAM, IID_ISTREAM};
    assert_ne!(IID_ISTREAM, IID_ISEQUENTIAL_STREAM);
}

proptest! {
    #[test]
    fn a_seek_stays_or_moves(by in any::<u32>(), origin in 0u32..4) {
        let mut streams = one();
        let moved = seek_stream(&mut streams, 8, Seek { by, origin }).unwrap();
        let at = streams.found(8).unwrap().0.at().unwrap();
        prop_assert_eq!(at, moved.unwrap_or(0));
    }

    #[test]
    fn a_pass_moves_forward(len in any::<u32>()) {
        let mut streams = one();
        pass(&mut streams, ComObject(8), len).unwrap();
        prop_assert_eq!(streams.found(8).unwrap().0.at().unwrap(), len);
    }

    #[test]
    fn a_room_is_inside_the_block(from in 0u32..64, len in 0u32..64, block in 0u32..64, size in 0u32..64) {
        let held = Held { start: 0x1000, size: block, resets_error: true };
        let room = room_of(held, Stretch { size, from, len });
        prop_assert_eq!(room.is_ok(), block >= size);
        if let Ok(room) = room {
            prop_assert_eq!((room.at, room.resets_error), (0x1000u32.wrapping_add(from), len != 0));
        }
    }

    #[test]
    fn a_status_names_the_type_and_size(size in 3u32.., wide in any::<bool>()) {
        let (width, len, size_at) = if wide { (Word::Wide, 20, 4) } else { (Word::Narrow, 18, 2) };
        let words = status_words(width, size);
        prop_assert_eq!((words.len(), words[size_at]), (len, size));
        prop_assert_eq!(words.iter().filter(|&&word| word != 0).count(), 2);
    }

    #[test]
    fn what_is_filled_is_peeked(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        let mut memory = memory();
        let room = Room { at: OUT, len: u32::try_from(bytes.len()).unwrap(), resets_error: false };
        fill(&mut Guest::sole(&mut memory), room, &bytes).unwrap();
        prop_assert_eq!(peek(&mut Guest::sole(&mut memory), room).unwrap(), bytes);
    }

    #[test]
    fn the_block_and_the_status_are_written(size in any::<u32>(), block in any::<u32>()) {
        let mut memory = memory();
        let mut streams = Streams::default();
        streams.open(8, Shared { memory: block, delete: false, size }).unwrap();
        let view = HStreams { guest: Guest::sole(&mut memory), streams: &mut streams };
        get_hglobal_from_stream(view, (Va::new(8), WordOut::narrow(Va::new(OUT)))).unwrap();
        prop_assert_eq!(Guest::sole(&mut memory).words::<1>(Va::new(OUT)).unwrap(), [block]);
        let view = HStreams { guest: Guest::sole(&mut memory), streams: &mut streams };
        stat(view, (ComObject(8), StatStgAt::narrow(Va::new(OUT)), Flags(0))).unwrap();
        prop_assert_eq!(Guest::sole(&mut memory).words::<3>(Va::new(OUT)).unwrap(), [0, 2, size]);
    }

    #[test]
    fn the_new_place_is_reported(by in 0u32..1000) {
        let mut memory = memory();
        let mut streams = one();
        let view = HStreams { guest: Guest::sole(&mut memory), streams: &mut streams };
        seek(view, (ComObject(8), LargeInteger(u64::from(by)), SeekOrigin(0), Va::new(OUT))).unwrap();
        prop_assert_eq!(Guest::sole(&mut memory).words::<2>(Va::new(OUT)).unwrap(), [by, 0]);
    }

    #[test]
    fn a_split_stream_starts_where_the_first_is(at in any::<u32>()) {
        let mut streams = one();
        streams.move_to(8, Spot::At(at)).unwrap();
        streams.split(Twins { from: 8, twin: 9 }).unwrap();
        prop_assert_eq!(streams.found(9).unwrap(), streams.found(8).unwrap());
    }
}
