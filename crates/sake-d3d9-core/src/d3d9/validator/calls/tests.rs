//! 検査の窓口の呼び返しの性質。

use proptest::prelude::*;

use super::*;
use crate::d3d9::world::{AT, DEVICE, World};

const VALIDATOR: u32 = 60;
const REPORT: u32 = 0x0040_1000;

fn world() -> World {
    World::with([(VALIDATOR, Kind::Validator(Box::default()))])
}

fn begin(world: &mut World, report: u32) -> Result<Step<Invoke, Telling>, Halt> {
    Told::<Begin>::start(world.lent(), (ComObject(VALIDATOR), Va::new(report), Param(7), Flags(0)))
}

fn returned() -> Returned {
    Returned { value: 0, blocks: Vec::new() }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn reports_reach_the_function_in_order(report in prop_oneof![Just(0), Just(REPORT)], this in prop_oneof![Just(VALIDATOR), Just(DEVICE)]) {
        let mut world = world();
        prop_assert!(matches!(CreateValidator::start(world.lent(), ()), Ok(Step::Ask(NewValidator, ()))));
        prop_assert!(matches!(CreateValidator::resume(world.lent(), (), VALIDATOR), Ok(Step::Done(answer)) if answer == Answer::new(VALIDATOR)));
        let ended = Told::<End>::start(world.lent(), (ComObject(this),));
        let wanted = refused(if this == DEVICE { D3d9Case::NotValidator } else { D3d9Case::ShaderRule });
        prop_assert!(matches!(ended, Err(halt) if halt == wanted));
        prop_assert!(matches!(begin(&mut world, report), Ok(Step::Done(answer)) if answer == Answer::new(0)));
        // 版の無いピクセルシェーダーは、検査をやめると報告して E_FAIL を返す。
        world.put(AT, &[0xFFFF_0400]);
        let instruction = (ComObject(VALIDATOR), Va::new(0), Number(3), Va::new(AT), DataLength(1));
        let step = Told::<Instruction>::start(world.lent(), instruction).expect("検査する");
        if report == 0 {
            prop_assert!(matches!(step, Step::Done(answer) if answer == Answer::new(0x8000_4005)));
        } else {
            let Step::Ask(invoke, telling) = step else { panic!("報告の関数を呼ぶ") };
            prop_assert_eq!(invoke.target, REPORT);
            prop_assert_eq!(invoke.args.len(), 6);
            prop_assert_eq!(invoke.args.last(), Some(&Argument::Value(7)));
            let after = Told::<Instruction>::resume(world.lent(), telling, returned());
            prop_assert!(matches!(after, Ok(Step::Done(answer)) if answer == Answer::new(0x8000_4005)));
        }
    }
}
