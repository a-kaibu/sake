//! ハンドルの表だけで答える関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::guest::{Guest, Va};

use super::{Naming, driver_id, stream_reset};
use crate::builtin::Place;
use crate::host::Object;
use crate::state::handles::Handles;

/// 書き出し先。
const OUT: u32 = 0x1000;

proptest! {
    #[test]
    fn prop_the_handle_calls_answer_by_the_table(object in prop_oneof![Just(0_u32), (0_u32..8).prop_map(|at| Object::Driver.handle(at).unwrap_or_default()), Just(Object::Open.handle(3).unwrap()), any::<u32>()], out in prop_oneof![Just(0_u32), Just(OUT)], flags in 0_u32..3) {
        let mut handles = Handles::default();
        handles.open.insert(Object::Open.handle(3).unwrap(), Place(1));
        let known = handles.behind(object).and_then(|place| Object::Driver.handle(place.0));
        let mut memory: BTreeMap<u32, u8> = (OUT..OUT.saturating_add(4)).map(|at| (at, 0)).collect();
        let view = Naming { guest: Guest::sole(&mut memory), handles: &handles };
        let answer = driver_id(view, (AcmHandle(object), sake_winapi::portable::HandleOut::narrow(Va::new(out)), Flags(flags))).unwrap().value;
        let expected = match known {
            None => 5,
            Some(_) if out == 0 => 11,
            Some(_) if flags != 0 => 10,
            Some(_) => 0,
        };
        prop_assert_eq!(answer, expected);
        let written = Guest::sole(&mut memory).words::<1>(Va::new(OUT)).unwrap();
        prop_assert_eq!(written, [known.filter(|_| expected == 0).unwrap_or(0)]);
        let reset = stream_reset(&mut handles, (AcmHandle(object), Flags(flags))).unwrap().value;
        prop_assert_eq!(reset, 5);
    }
}
