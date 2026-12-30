use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;

use super::*;
use crate::driver::Driver;
use crate::driver::tests::wgl;
use crate::glu::quadric::Sphere;

proptest! {
    /// 範囲の外の半径は何も出さない。知らせる関数を持つ GLUquadric だけが呼び出しを返す。
    #[test]
    fn a_bad_radius_draws_nothing(radius in -8.0_f64..-0.5, on_error in 0_u32..3) {
        let (mut driver, mut memory) = (Driver::default(), (0x100..0x200).map(|at| (at, 0)).collect::<BTreeMap<u32, u8>>());
        let quad = Va::new(0x100);
        let mut state = wgl(&mut driver, &mut memory);
        let written = Kept { on_error, ..Kept::NEW }.write(&mut state.guest, quad);
        prop_assert!(written.is_ok());
        let drawing = solid(state, quad, Shape::Sphere(Sphere { radius, slices: 8, stacks: 8 }));
        let told = match drawing {
            Ok(Drawing::Report(invoke)) => invoke.target,
            Ok(Drawing::Nothing) => 0,
            other => return Err(TestCaseError::fail(format!("{other:?}"))),
        };
        prop_assert_eq!(told, on_error);
    }
}
