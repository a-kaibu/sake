use proptest::prelude::*;

use super::pass::{CHUNK, Flush, Pass, Progress};
use super::stream::{SIZE, Stream};
use super::{BUF_ERROR, OK, STREAM_ERROR, VERSION_ERROR, init_refusal};

proptest! {
    #[test]
    fn init_checks_the_version_before_the_stream(version in proptest::option::of(b'0'..=b'9'), size in prop_oneof![Just(112_u32), any::<u32>()], at in prop_oneof![Just(0_u64), any::<u64>()]) {
        // zlib の順の書き下し
        let expected = match (version, size, at) {
            (Some(b'1'), 112, 0) => Some(STREAM_ERROR),
            (Some(b'1'), 112, _) => None,
            _ => Some(VERSION_ERROR),
        };
        prop_assert_eq!(init_refusal(version, size, at), expected);
    }

    #[test]
    fn fields_survive_a_round_trip(bytes in proptest::collection::vec(any::<u8>(), SIZE)) {
        let bytes: [u8; SIZE] = bytes.try_into().unwrap();
        let mut again = bytes;
        Stream::read(&bytes).store(&mut again);
        prop_assert_eq!(again, bytes);
        let mut zeros = [0_u8; SIZE];
        Stream::read(&bytes).store(&mut zeros);
        prop_assert_eq!(Stream::read(&zeros), Stream::read(&bytes));
        prop_assert_eq!(&zeros[80..88], &[0_u8; 8]);
    }

    #[test]
    fn a_missing_buffer_is_refused(next_in in 0_u64..2, avail_in in 0_u32..2, next_out in 0_u64..2) {
        let stream = Stream { next_in, avail_in, next_out, ..Stream::default() };
        prop_assert_eq!(stream.lacks_a_buffer(), next_out == 0 || (next_in == 0 && avail_in == 1));
    }

    #[test]
    fn progress_moves_every_counter(used in 0_u32..1000, made in 0_u32..1000, start in any::<u32>()) {
        let before = Stream { next_in: 5, avail_in: start, total_in: 7, next_out: 9, avail_out: start, total_out: 11, ..Stream::default() };
        let mut pass = Pass::new(&before, Flush::Running);
        pass.used = u64::from(used);
        pass.made = u64::from(made);
        let after = before.advanced(&pass);
        prop_assert_eq!((after.next_in, after.total_in, after.avail_in), (u64::from(used).saturating_add(5), u64::from(used).saturating_add(7), start.wrapping_sub(used)));
        prop_assert_eq!((after.next_out, after.total_out, after.avail_out), (u64::from(made).saturating_add(9), u64::from(made).saturating_add(11), start.wrapping_sub(made)));
    }

    #[test]
    fn chunks_cover_the_call(input in 0_u32..0x3_0000, room in 1_u32..0x3_0000, finish in any::<bool>()) {
        // 入力 1 バイトから出力 1 バイトを作る流れのモデル: 区切って解いても、少ない方の数だけ進む
        let flush = if finish { Flush::Finish } else { Flush::Running };
        let mut pass = Pass::new(&Stream { avail_in: input, avail_out: room, ..Stream::default() }, flush);
        let code = loop {
            let chunk = pass.chunk();
            prop_assert!(chunk.take <= CHUNK && chunk.room <= CHUNK);
            let moved = chunk.take.min(chunk.room);
            let code = if moved == 0 { BUF_ERROR } else { OK };
            if let Err(code) = pass.after(chunk, Progress { used: moved, made: moved, code }) {
                break code;
            }
        };
        let moved = u64::from(input.min(room));
        prop_assert_eq!((pass.used, pass.made), (moved, moved));
        prop_assert_eq!(code, if moved == 0 || finish { BUF_ERROR } else { OK });
    }

    #[test]
    fn an_unfinished_call_says_what_zlib_says(used in 0_u32..3, made in 0_u32..3, code in -5_i32..=1, finish in any::<bool>()) {
        let flush = if finish { Flush::Finish } else { Flush::Running };
        let mut pass = Pass::new(&Stream { avail_in: 10, avail_out: 10, ..Stream::default() }, flush);
        let chunk = pass.chunk();
        let got = pass.after(chunk, Progress { used, made, code });
        // zlib の inflate の終わりの式
        let expected = if code == OK && ((used == 0 && made == 0) || finish) { BUF_ERROR } else if code == BUF_ERROR && (used, made) != (0, 0) { if finish { BUF_ERROR } else { OK } } else { code };
        prop_assert_eq!(got, Err(expected));
    }
}
