use proptest::prelude::*;
use sake_num::Halves;

use super::*;

const THIS: ComObject = ComObject(0x1000);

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

const NEW: One = One(Flow::New);
const OPEN: One = One(Flow::Over(1));

fn lent(flows: &One) -> State<'_> {
    State { flows }
}

proptest! {
    #[test]
    fn a_stream_is_laid_once(under in 1_u32..) {
        let under = ComObject(under);
        let Ok(Step::Ask(asked, next)) = InitializeFromIStream::start(lent(&NEW), (THIS, under)) else { panic!("頼みが無い") };
        prop_assert_eq!(asked, Wanted::Lay { this: THIS.0, under: under.0, flow: Flow::Over(under.0) });
        let done = matches!(InitializeFromIStream::resume(lent(&NEW), next, Laid), Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(done);
        let again = InitializeFromIStream::start(lent(&OPEN), (THIS, under));
        let wrong = matches!(again, Ok(Step::Done(Answer { value: 0x8898_2f04, .. })));
        prop_assert!(wrong);
        let null = InitializeFromIStream::start(lent(&NEW), (THIS, ComObject(0)));
        let invalid = matches!(null, Ok(Step::Done(Answer { value: 0x8007_0057, .. })));
        prop_assert!(invalid);
    }

    #[test]
    fn a_region_keeps_its_own_place(under in 1_u32.., start in any::<u64>(), size in any::<u64>()) {
        let (from, long) = (Halves::of(start), Halves::of(size));
        let args = (THIS, ComObject(under), Offset(from.low), Offset(from.high), DataLength(long.low), Offset(long.high));
        let Ok(Step::Ask(asked, next)) = InitializeFromIStreamRegion::start(lent(&NEW), args) else { panic!("頼みが無い") };
        prop_assert_eq!(asked, Wanted::Lay { this: THIS.0, under, flow: Flow::Region { under, start, size, at: Spot::At(0) } });
        let done = matches!(InitializeFromIStreamRegion::resume(lent(&NEW), next, Laid), Ok(Step::Done(Answer { value: 0, .. })));
        prop_assert!(done);
        let null = (THIS, ComObject(0), args.2, args.3, args.4, args.5);
        let handle = matches!(InitializeFromIStreamRegion::start(lent(&OPEN), null), Ok(Step::Done(Answer { value: 0x8007_0006, .. })));
        prop_assert!(handle);
    }

    #[test]
    fn a_file_is_opened_only_by_a_named_new_stream(name in 1_u32.., access in any::<u32>()) {
        let args = (THIS, Va::new(name), AccessMask(access));
        let Ok(Step::Ask(asked, next)) = InitializeFromFilename::start(lent(&NEW), args) else { panic!("頼みが無い") };
        prop_assert_eq!(asked, Wanted::Open { this: THIS.0, name: Va::new(name), access });
        let stuck = matches!(InitializeFromFilename::resume(lent(&NEW), next, Laid), Err(Halt::Broken(_)));
        prop_assert!(stuck);
        let open = matches!(InitializeFromFilename::start(lent(&OPEN), args), Ok(Step::Done(Answer { value: 0x8898_2f04, .. })));
        prop_assert!(open);
    }
}
