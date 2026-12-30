//! 形式の一覧の関数の性質。

use proptest::prelude::*;

use super::*;
use crate::testing::{BASE, Mapped, PLACES};

/// 一覧を尋ねる二つの関数と、その一覧。
type Sizes = fn(State<'_>, (Va, Va)) -> Result<Answer, Halt>;
type Lists = fn(State<'_>, (DataLength, DataLength, Va)) -> Result<Answer, Halt>;

fn state(memory: &mut Mapped, running: bool) -> State<'_> {
    State { running, guest: memory.guest() }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_lists_are_told_in_full(wrong in prop_oneof![Just(0_u32), Just(1), Just(u32::MAX)], running: bool) {
        let asks: [(Sizes, Lists, List); 2] = [(get_image_decoders_size, get_image_decoders, DECODERS), (get_image_encoders_size, get_image_encoders, ENCODERS)];
        for (sizes, lists, list) in asks {
            let mut memory = Mapped::new(&[0; PLACES]);
            let (count, bytes) = (Va::new(BASE), Va::new(BASE.wrapping_add(4)));
            let number = u32::try_from(list.number()).unwrap_or(0);
            let size = u32::try_from(list.size()).unwrap_or(0);
            let told = sizes(state(&mut memory, running), (count, bytes));
            if !running {
                let refused = Err(Halt::Refused(GdiplusCase::StoppedCodecs.into()));
                prop_assert_eq!(told, refused);
                prop_assert_eq!(lists(state(&mut memory, running), (DataLength(number), DataLength(size), count)), refused);
                continue;
            }
            prop_assert_eq!(told, Ok(status(Status::Ok)));
            prop_assert_eq!((memory.read(BASE), memory.read(BASE.wrapping_add(4))), (Some(number), Some(size)));
            let out = Va::new(BASE);
            let exact = wrong == 0;
            let asked = (DataLength(number.wrapping_add(wrong)), DataLength(size), out);
            if !exact {
                prop_assert_eq!(lists(state(&mut memory, true), asked), Ok(status(Status::GenericError)));
            }
            prop_assert_eq!(lists(state(&mut memory, true), (DataLength(number), DataLength(size.wrapping_add(1)), out)), Ok(status(Status::GenericError)));
            prop_assert_eq!(lists(state(&mut memory, true), (DataLength(number), DataLength(size), Va::new(0))), Ok(status(Status::GenericError)));
            let mut room = Mapped::new(&vec![0; list.size()]);
            prop_assert_eq!(lists(state(&mut room, true), (DataLength(number), DataLength(size), out)), Ok(status(Status::Ok)));
            let Some(found) = written(list, BASE) else { return Err(TestCaseError::fail("並びが無い")) };
            let start = u32::from_le_bytes(found.first_chunk::<4>().copied().unwrap_or_default());
            prop_assert_eq!(room.read(BASE), Some(start));
            prop_assert!(lists(state(&mut memory, true), (DataLength(number), DataLength(size), out)).is_err());
        }
    }
}
