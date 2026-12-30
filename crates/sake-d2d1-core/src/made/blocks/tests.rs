use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::made::Factories;
use crate::tests::{put, words};

struct One;

impl Factories for One {
    fn is_factory(&self, at: u32) -> bool {
        at == 1
    }

    fn geometry_factory(&self, _at: u32) -> Option<u32> {
        None
    }
}

fn memory() -> BTreeMap<u32, u8> {
    (0x100..0x140).chain(0x1000..0x1020).map(|at| (at, 0)).collect()
}

fn shaper(memory: &mut BTreeMap<u32, u8>) -> Shaper<'_> {
    Shaper { factories: &One, guest: Guest::sole(memory) }
}

#[test]
fn the_factory_reports_its_dots() {
    let mut memory = memory();
    let done = Ok(Answer::new(S_OK));
    assert_eq!(reload_system_metrics(shaper(&mut memory), (ComObject(1),)), done);
    assert_eq!(get_desktop_dpi(shaper(&mut memory), (ComObject(1), Va::new(0x100), Va::new(0x104))), done);
    assert_eq!(words(&mut memory, 0x100, 2), [0x42C0_0000; 2]);
    assert!(reload_system_metrics(shaper(&mut memory), (ComObject(2),)).is_err());
    assert!(get_desktop_dpi(shaper(&mut memory), (ComObject(1), Va::new(0), Va::new(0x104))).is_err());
}

#[test]
fn a_block_keeps_what_it_reads() {
    let mut memory = memory();
    put(&mut memory, 0x1000, &[0x1010]);
    put(&mut memory, 0x1014, &[0x2001]);
    let args = (ComObject(1), Va::new(0), Va::new(0x1000), Va::new(0x100));
    let Step::Ask(Blocking::Build(building), next) = CreateDrawingStateBlock::start(shaper(&mut memory), args).unwrap() else { panic!("区画を頼む") };
    assert_eq!(building, Building { factory: 1, shape: Shape::Block(PLAIN_STATE, 0x1000) });
    let Step::Ask(Blocking::Call(invoke), next) = CreateDrawingStateBlock::resume(shaper(&mut memory), next, 0x3000).unwrap() else { panic!("AddRef を呼ぶ") };
    assert_eq!(invoke.target, 0x2001);
    assert_eq!(words(&mut memory, 0x100, 1), [0x3000]);
    assert_eq!(CreateDrawingStateBlock::resume(shaper(&mut memory), next, 1), Ok(Step::Done(Answer::new(0))));
}

proptest! {
    /// 描画の状態の語は、そのまま区画に渡る。
    #[test]
    fn any_state_is_kept(state in any::<[u32; 12]>()) {
        let mut memory = memory();
        put(&mut memory, 0x100, &state);
        let args = (ComObject(1), Va::new(0x100), Va::new(0), Va::new(0x130));
        let step = CreateDrawingStateBlock::start(shaper(&mut memory), args);
        let building = Blocking::Build(Building { factory: 1, shape: Shape::Block(state, 0) });
        prop_assert_eq!(step, Ok(Step::Ask(building, Blocked::Placing { out: 0x130, params: 0 })));
        let next = Blocked::Placing { out: 0x130, params: 0 };
        prop_assert_eq!(CreateDrawingStateBlock::resume(shaper(&mut memory), next, 7), Ok(Step::Done(Answer::new(S_OK))));
    }

    /// 工場の方法は、工場でない番地を断る。
    #[test]
    fn only_the_factory_answers(at in 0..4u32) {
        let mut memory = memory();
        let reloaded = reload_system_metrics(shaper(&mut memory), (ComObject(at),));
        let dots = get_desktop_dpi(shaper(&mut memory), (ComObject(at), Va::new(0x100), Va::new(0x104)));
        prop_assert_eq!((reloaded.is_ok(), dots.is_ok()), (at == 1, at == 1));
    }
}
