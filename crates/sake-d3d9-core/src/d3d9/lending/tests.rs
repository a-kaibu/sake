use proptest::prelude::*;
use sake_gdi32_core::dc::{Hgdi, Lent};
use sake_winapi::args::{ComObject, Hdc};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

use super::{GetSurfaceDc, ReleaseSurfaceDc};
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::refused;
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::image::POOL_DEFAULT;
use crate::d3d9::world::{AT, MEMORY, NOWHERE, World, plain, surface};

const SURFACE: u32 = 0x40;

/// 面に DC を求め、借りる頼みなら `dc` を渡して終わりまで進める。
fn get(world: &mut World, out: u32, dc: u32) -> Result<Answer, sake_winapi::step::Halt> {
    match GetSurfaceDc::start(world.lent(), (ComObject(SURFACE), Va::new(out)))? {
        Step::Done(answer) => Ok(answer),
        Step::Ask(ask, next) => {
            assert_eq!(ask.0.bits, Va::new(MEMORY));
            let Step::Done(answer) = GetSurfaceDc::resume(world.lent(), next, Lent::new(Hgdi(dc), Hgdi(dc.wrapping_add(1))))? else {
                panic!("頼みは一つ");
            };
            Ok(answer)
        }
    }
}

/// 面に `dc` を返し、返した DC を答えと組にする。
fn release(world: &mut World, dc: u32) -> (Option<u32>, Answer) {
    match ReleaseSurfaceDc::start(world.lent(), (ComObject(SURFACE), Hdc(dc))).expect("面") {
        Step::Done(answer) => (None, answer),
        Step::Ask(ask, this) => {
            let Step::Done(answer) = ReleaseSurfaceDc::resume(world.lent(), this, ()).expect("続き") else {
                panic!("頼みは一つ");
            };
            (Some(ask.0.handle()), answer)
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_dc_is_lent_once_and_returned(dc in 1u32..0x1000, other in 1u32..0x1000) {
        let mut world = World::with([(SURFACE, plain(POOL_DEFAULT, MEMORY))]);
        prop_assert_eq!(get(&mut world, AT, dc), Ok(Answer::new(D3D_OK)));
        prop_assert_eq!(world.word(AT), dc);
        prop_assert_eq!(get(&mut world, AT, other), Ok(Answer::new(INVALIDCALL)));
        if other != dc {
            prop_assert_eq!(release(&mut world, other), (None, Answer::new(INVALIDCALL)));
        }
        prop_assert_eq!(release(&mut world, dc), (Some(dc), Answer::new(D3D_OK)));
        prop_assert_eq!(release(&mut world, dc), (None, Answer::new(INVALIDCALL)));
        let unwritable = get(&mut world, NOWHERE, other);
        prop_assert_eq!(unwritable, Err(refused(D3d9Case::UnwritableOut)));
    }
}

#[test]
fn a_hosted_surface_lends_no_dc() {
    let mut world = World::with([(SURFACE, surface(0))]);
    assert_eq!(get(&mut world, AT, 5), Ok(Answer::new(INVALIDCALL)));
}
