use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Operation, Step};

use super::{Fitted, GetState};
use crate::driver::Driver;
use crate::driver::surfacing::{Surfaced, Surfacing};
use crate::driver::tests::{thread, wgl, window};
use crate::frame::cells::Cells;
use crate::held::ContextHandle;

type Get = Fitted<GetState<i32>>;

/// GL_VIEWPORT。
const VIEWPORT: u32 = 0x0ba2;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// 文脈が無ければ何も尋ねない。あれば DC の今の大きさに面を合わせてから値を書く。
    #[test]
    fn a_state_is_read_after_fitting(width in 1..6_u32, height in 1..6_u32, resized in 1..6_u32) {
        let (mut driver, mut memory) = (Driver::default(), (0x100..0x110).map(|at| (at, 0xff_u8)).collect::<BTreeMap<u32, u8>>());
        let arguments = (GlEnum(VIEWPORT), Va::new(0x100));
        prop_assert!(matches!(Get::start(wgl(&mut driver, &mut memory), arguments), Ok(Step::Done(_))));
        let aim = window(sake_geom::Size { width, height });
        driver.set(aim, 1).unwrap();
        let context = ContextHandle(driver.create(aim).unwrap().value);
        driver.make_current(thread(1), Hgdi(5), aim, context).unwrap();
        let Ok(Step::Ask(Surfacing::Aim(dc), fitting)) = Get::start(wgl(&mut driver, &mut memory), arguments) else { panic!("DC を尋ねる") };
        prop_assert_eq!(dc, Hgdi(5));
        let replied = Surfaced::Aim(Some(window(sake_geom::Size { width: resized, height })));
        let Ok(Step::Ask(Surfacing::Cells { format, .. }, fitting)) = Get::resume(wgl(&mut driver, &mut memory), fitting, replied) else { panic!("画素を尋ねる") };
        let Ok(Step::Done(_)) = Get::resume(wgl(&mut driver, &mut memory), fitting, Surfaced::Cells(Cells::new(format, false, &[]))) else { panic!("答える") };
        let (_, target, _) = driver.aimed(thread(1)).unwrap();
        prop_assert_eq!(driver.surface(target).unwrap().size(), sake_geom::Size { width: resized, height });
        let words: Vec<u32> = (0..4_u32).map(|at| u32::from_le_bytes([0, 1, 2, 3].map(|step| memory.get(&(0x100_u32.saturating_add(at.saturating_mul(4)).saturating_add(step))).copied().unwrap()))).collect();
        prop_assert_eq!(words, vec![0, 0, width, height]);
    }
}
