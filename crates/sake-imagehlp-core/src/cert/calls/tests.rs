//! 証明書の 5 つの関数の性質。Windows との照合は guest/imagecert.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{Flags, Handle, Index as Nth};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation as _, Step};
use sake_winfiles::rework::sole::{FILE, SoleFile};

use super::{Add, Asking, Data, Enumerate, Header, INVALID, Question, Remove};
use crate::cases::ImagehlpCase;
use crate::cert::tests::image;

const OUT: Va = Va::new(0x100);
const LENGTH: Va = Va::new(0x80);
const GIVEN: Va = Va::new(0x2000);
const DONE: Answer = Answer::fail(WinError::SUCCESS, 1);

/// `Q` を最後まで進めた答え。
fn call<Q: Question>(world: &mut SoleFile, args: Q::Args) -> Result<Answer, Halt> {
    let mut step = Asking::<Q>::start(world, args)?;
    loop {
        match step {
            Step::Done(answer) => return Ok(answer),
            Step::Ask(rework, next) => {
                let got = world.perform(rework);
                step = Asking::<Q>::resume(world, next, got)?;
            }
        }
    }
}

/// 長さが `lengths` の証明書を持つ像を開いたもの。
fn holding(lengths: &[u32]) -> SoleFile {
    SoleFile::new(image(lengths, 0, 0, (14, 0)))
}

fn position(world: &SoleFile) -> u64 {
    world.files.get(world.key).unwrap().position()
}

fn word(world: &SoleFile, at: Va) -> u32 {
    u32::from_le_bytes(world.heap.read(at, 4).try_into().unwrap())
}

/// 型 2 の証明書 (長さは 8 の倍数)。
fn certificate() -> impl Strategy<Value = Vec<u8>> {
    (1_u32..8, any::<u8>()).prop_map(|(eights, fill)| {
        let length = eights.saturating_mul(8).saturating_add(8);
        let mut bytes = [length, 0x0002_0200].map(u32::to_le_bytes).concat();
        bytes.resize(usize::try_from(length).unwrap(), fill);
        bytes
    })
}

proptest! {
    #[test]
    fn an_added_certificate_is_read_back_and_removed(held in prop::collection::vec((1_u32..4).prop_map(|eights| eights.saturating_mul(8)), 0..4), given in certificate(), seek in 0_u64..64) {
        let mut world = holding(&held);
        let before = world.content.clone();
        let count = u32::try_from(held.len()).unwrap();
        world.heap.guest().write(GIVEN, &given).unwrap();
        prop_assert_eq!(call::<Add>(&mut world, (FILE, GIVEN, OUT)), Ok(DONE));
        prop_assert_eq!(word(&world, OUT), count);
        prop_assert_eq!(position(&world), u64::try_from(world.content.len()).unwrap());

        prop_assert_eq!(call::<Enumerate>(&mut world, (FILE, Flags(0xFF), OUT, Va::new(0), Nth(0))), Ok(DONE));
        prop_assert_eq!(word(&world, OUT), count.saturating_add(1));

        prop_assert_eq!(call::<Header>(&mut world, (FILE, Nth(count), OUT)), Ok(DONE));
        prop_assert_eq!(world.heap.read(OUT, 8), given.get(..8).unwrap());

        let length = u32::try_from(given.len()).unwrap();
        world.heap.guest().write(LENGTH, &[0; 4]).unwrap();
        prop_assert_eq!(call::<Data>(&mut world, (FILE, Nth(count), OUT, LENGTH)), Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
        prop_assert_eq!(word(&world, LENGTH), length);
        prop_assert_eq!(call::<Data>(&mut world, (FILE, Nth(count), OUT, LENGTH)), Ok(DONE));
        prop_assert_eq!(world.heap.read(OUT, length), given);

        // 無い番号は位置を動かさない。
        world.files.seek(world.key, seek);
        prop_assert_eq!(call::<Header>(&mut world, (FILE, Nth(count.saturating_add(1)), OUT)), Ok(INVALID));
        prop_assert_eq!(position(&world), seek);

        world.mapped = true;
        prop_assert_eq!(call::<Remove>(&mut world, (FILE, Nth(count))), Err(Halt::Refused(ImagehlpCase::MappedCertificateShrink.into())));
        world.mapped = false;
        prop_assert_eq!(call::<Remove>(&mut world, (FILE, Nth(count))), Ok(DONE));
        prop_assert_eq!(world.content.len(), before.len());
        prop_assert_eq!(position(&world), u64::try_from(before.len()).unwrap());
    }

    #[test]
    fn missing_outputs_and_handles_are_invalid(handle in prop_oneof![Just(0_u32), 5_u32..64]) {
        let mut world = holding(&[8]);
        let (null, wrong) = (Va::new(0), Handle(handle));
        prop_assert_eq!(call::<Header>(&mut world, (FILE, Nth(0), null)), Ok(INVALID));
        prop_assert_eq!(call::<Data>(&mut world, (FILE, Nth(0), OUT, null)), Ok(INVALID));
        prop_assert_eq!(call::<Enumerate>(&mut world, (FILE, Flags(0xFE), OUT, null, Nth(0))), Ok(INVALID));
        prop_assert_eq!(call::<Add>(&mut world, (FILE, null, OUT)), Ok(INVALID));
        prop_assert_eq!(call::<Header>(&mut world, (wrong, Nth(0), OUT)), Ok(INVALID));
        prop_assert_eq!(call::<Remove>(&mut world, (wrong, Nth(0))), Ok(INVALID));
        prop_assert_eq!(call::<Header>(&mut SoleFile::new(Vec::new()), (FILE, Nth(0), OUT)), Ok(INVALID));
    }
}
