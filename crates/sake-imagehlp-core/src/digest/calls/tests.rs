//! ImageGetDigestStream の性質。Windows との照合は guest/imagedigest.c から imagedigest6.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Argument;
use sake_winapi::step::{Answer, Operation as _, Step};
use sake_winfiles::rework::sole::{FILE, SoleFile};

use super::{DigestStream, Got, INVALID, Want};
use crate::digest::plan;
use crate::digest::tests::image;

const FUNCTION: u32 = 0x40_1000;
const HANDLE: u32 = 0x1234_5678;

/// 関数が `limit` 回目の呼び出しで 0 を返す時の、答えと渡ったバイト列。
fn streamed(world: &mut SoleFile, level: u32, limit: usize) -> (Answer, Vec<Vec<u8>>) {
    let mut fed = Vec::new();
    let mut step = DigestStream::start(world, (FILE, Flags(level), Va::new(FUNCTION), Va::new(HANDLE))).unwrap();
    loop {
        match step {
            Step::Done(answer) => return (answer, fed),
            Step::Ask(want, next) => {
                let got = match want {
                    Want::Read(rework) => Got::Read(world.perform(rework)),
                    Want::Feed(invoke) => {
                        assert_eq!(invoke.target, FUNCTION);
                        let [Argument::Value(HANDLE), Argument::Value(block), Argument::Value(length)] = invoke.args[..] else { panic!("別の引数") };
                        fed.push(world.heap.read(Va::new(block), length));
                        Got::Fed(u32::from(fed.len() < limit))
                    }
                };
                step = DigestStream::resume(world, next, got).unwrap();
            }
        }
    }
}

proptest! {
    #[test]
    fn the_planned_bytes_are_fed_in_order(level in 0_u32..8, limit in 1_usize..12) {
        let file = image(&[(b".text", 0x1000, 0x400, 0x200), (b".data", 0x2000, 0x600, 0x100)], &[], 0x800);
        let planned = plan(&file, level).unwrap();
        let mut world = SoleFile::new(file);
        let (answer, fed) = streamed(&mut world, level, limit);
        let whole = limit > planned.chunks.len();
        let expected = match (whole, planned.complete) {
            (false, _) => Answer::fail(WinError::OPERATION_ABORTED, 0),
            (true, true) => Answer::fail(WinError::SUCCESS, 1),
            (true, false) => INVALID,
        };
        prop_assert_eq!(answer, expected);
        prop_assert_eq!(&fed, &planned.chunks.iter().take(limit).cloned().collect::<Vec<_>>());
        prop_assert!(world.heap.blocks.is_empty());
    }

    #[test]
    fn bytes_that_are_no_image_are_invalid(file in prop::collection::vec(any::<u8>(), 0..64)) {
        prop_assert_eq!(streamed(&mut SoleFile::new(file), 0, 1), (INVALID, Vec::new()));
    }
}
