use proptest::prelude::*;
use sake_num::Halves;
use sake_ole32_core::flow::Spot;
use sake_ordered::BTreeMap;

use super::*;
use crate::testing::word;

const THIS: ComObject = ComObject(0x1000);
const BUFFER: u32 = 0x4000;
const OUT: u32 = 0x5000;

struct One(Flow);

impl Flows for One {
    fn flow(&self, at: u32) -> Option<Flow> {
        (at == THIS.0).then_some(self.0)
    }

    fn set(&mut self, _: u32, flow: Flow) -> bool {
        self.0 = flow;
        true
    }
}

const MEMORY: One = One(Flow::Memory { start: 0, size: 8, at: Spot::At(0) });

fn lent(memory: &mut BTreeMap<u32, u8>) -> State<'_> {
    State { flows: &MEMORY, guest: Guest::sole(memory) }
}

fn cleared() -> BTreeMap<u32, u8> {
    (BUFFER..BUFFER + 8).chain(OUT..OUT + 72).map(|at| (at, 0xcc)).collect()
}

proptest! {
    #[test]
    fn read_bytes_are_written_with_their_count(bytes in prop::collection::vec(any::<u8>(), 0..8), count in any::<u32>()) {
        let mut memory = cleared();
        let args = (THIS, Va::new(BUFFER), DataLength(count), Va::new(OUT));
        let Ok(Step::Ask(asked, next)) = Read::start(lent(&mut memory), args) else { panic!("頼みが無い") };
        prop_assert_eq!(asked, Wanted::Pull { this: THIS.0, count });
        let done = matches!(Read::resume(lent(&mut memory), next, Supplied::Pulled(bytes.clone())), Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(done);
        prop_assert_eq!(word(&memory, OUT), u32::try_from(bytes.len()).unwrap());
        let written = (BUFFER..).zip(&bytes).all(|(at, byte)| memory.get(&at) == Some(byte));
        prop_assert!(written);
        let Ok(Step::Ask(asked, next)) = Write::start(lent(&mut memory), args) else { panic!("頼みが無い") };
        prop_assert_eq!(asked, Wanted::Push { this: THIS.0, from: Va::new(BUFFER), count });
        let done = matches!(Write::resume(lent(&mut memory), next, Supplied::Pushed(count)), Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(done);
        prop_assert_eq!(word(&memory, OUT), count);
        let empty = Read::start(lent(&mut memory), (THIS, Va::new(0), DataLength(count), Va::new(OUT)));
        let invalid = matches!(empty, Ok(Step::Done(Answer { value: 0x8007_0057, .. })));
        prop_assert!(invalid);
    }

    #[test]
    fn a_failed_seek_still_tells_the_outer_position(low in any::<u32>(), high in any::<u32>(), origin in 0_u32..3, outer in any::<Option<u64>>(), code in 0x8000_0000_u32..) {
        let mut memory = cleared();
        let args = (THIS, Offset(low), Offset(high), SeekOrigin(origin), Va::new(OUT));
        let Ok(Step::Ask(Wanted::Go { by, .. }, next)) = Seek::start(lent(&mut memory), args) else { panic!("頼みが無い") };
        prop_assert_eq!(by, Halves { low, high }.whole().cast_signed());
        let Ok(Step::Ask(asked, next)) = Seek::resume(lent(&mut memory), next, Supplied::Went(Err(code))) else { panic!("頼みが無い") };
        prop_assert_eq!(asked, Wanted::Outer { this: THIS.0 });
        let Ok(Step::Done(answer)) = Seek::resume(lent(&mut memory), next, Supplied::Outer(outer)) else { panic!("続きが残った") };
        prop_assert_eq!(answer.value, code);
        let told = u64::from(word(&memory, OUT)) | u64::from(word(&memory, OUT + 4)) << 32;
        prop_assert_eq!(told, outer.unwrap_or(0xcccc_cccc_cccc_cccc));
    }

    #[test]
    fn a_stat_gives_the_size(size in any::<u32>()) {
        let mut memory = cleared();
        let Ok(Step::Ask(_, next)) = Stat::start(lent(&mut memory), (THIS, Va::new(OUT), Flags(0))) else { panic!("頼みが無い") };
        let done = matches!(Stat::resume(lent(&mut memory), next, Supplied::Extent(u64::from(size), None)), Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(done);
        prop_assert_eq!(word(&memory, OUT + 8), size);
        let times = Times { written: u64::from(size).saturating_add(1), created: 2, accessed: u64::MAX };
        let done = matches!(Stat::resume(lent(&mut memory), next, Supplied::Extent(u64::from(size), Some(times))), Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(done);
        let told = [16, 24, 32].map(|at| u64::from(word(&memory, OUT.saturating_add(at))) | u64::from(word(&memory, OUT.saturating_add(at).saturating_add(4))) << 32);
        prop_assert_eq!(told, [times.written, times.created, times.accessed]);
    }
}
