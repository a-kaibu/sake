use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;

use super::{DirectDrawCreate, DirectDrawCreateEx};
use crate::borrow::bench::{DATA, OUT, THIS, memory, run, table, word};
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::create::{Creating as _, NewFace, Plan};
use crate::faces::DrawVersion;
use crate::objects::Kind;
use crate::planes::Owner;

proptest! {
    #[test]
    fn ddraw_creation_makes_the_asked_version(at in 0x1000u32..) {
        let mut table = table(Kind::Texture { core: Owner::borrowed(0).face });
        let mut memory = memory();
        let planned = run(&mut table, &mut memory, |state| DirectDrawCreate::plan(state, (Va::new(0), OUT, ComObject(0)))).unwrap();
        let Plan::Make(face, founding) = planned else { panic!("作らない") };
        prop_assert_eq!(face, NewFace::Draw(DrawVersion::First));
        prop_assert_eq!(run(&mut table, &mut memory, |state| DirectDrawCreate::finish(state, founding, at)).unwrap(), DD_OK);
        prop_assert_eq!(word(&mut memory, OUT), at);
        prop_assert_eq!(table.draw_version(at).ok(), Some(DrawVersion::First));
    }

    #[test]
    fn ddraw_creation_refuses_aggregation_and_other_iids(outer in 1u32.., data in 0u32..2) {
        let mut table = table(Kind::Texture { core: THIS.0 });
        let mut memory = memory();
        prop_assert!(run(&mut table, &mut memory, |state| DirectDrawCreate::plan(state, (Va::new(0), OUT, ComObject(outer)))).map(drop).is_err());
        let planned = run(&mut table, &mut memory, |state| DirectDrawCreateEx::plan(state, (Va::new(data), OUT, DATA, ComObject(0))));
        if data == 0 {
            prop_assert!(matches!(planned, Ok(Plan::Done(E_INVALIDARG))));
        } else {
            prop_assert!(planned.is_err());
        }
    }
}
