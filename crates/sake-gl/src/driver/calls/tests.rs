use proptest::prelude::*;
use sake_gdi32_core::dc::Hgdi;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Coord, Extent, GlBits};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Operation, Step};

use super::{AimOf, Aimed, CreateContext, Hglrc, MakeCurrent, Wgl, add_swap_hint_rect, copy_context, delete_context, get_current_context, get_current_dc, reply, share_lists, unmeasured, win_error};
use crate::driver::Driver;
use crate::driver::tests::{thread, window};
use crate::surface::{Answer, Refused, Unmeasured};

fn wgl(driver: &mut Driver) -> Wgl<'_> {
    Wgl { driver, thread: thread(1), exact: false, loaded: true, guest: Guest::sole(Box::leak(Box::<BTreeMap<u32, u8>>::default())) }
}

fn created(driver: &mut Driver) -> u32 {
    let Ok(Step::Ask(AimOf(dc), ())) = Aimed::<CreateContext>::start(wgl(driver), (Hgdi(7),)) else { return 0 };
    let Ok(Step::Done(answer)) = Aimed::<CreateContext>::resume(wgl(driver), (), Some(window(sake_geom::Size { width: 4, height: 4 }))) else { return 0 };
    assert_eq!(dc, Hgdi(7));
    answer.value
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// 作って今のものにした文脈と DC が読み戻せて、外して消せば無くなる。
    #[test]
    fn the_current_context_is_read_back(dc in 1_u32..100, x in any::<i32>()) {
        let mut driver = Driver::default();
        driver.set(window(sake_geom::Size { width: 4, height: 4 }), 1).unwrap();
        let context = created(&mut driver);
        let Ok(Step::Ask(_, next)) = Aimed::<MakeCurrent>::start(wgl(&mut driver), (Hgdi(dc), Hglrc(context))) else { panic!("DC を尋ねる") };
        let Ok(Step::Done(made)) = Aimed::<MakeCurrent>::resume(wgl(&mut driver), next, Some(window(sake_geom::Size { width: 4, height: 4 }))) else { panic!("つなぐ") };
        prop_assert_eq!(made.value, 1);
        prop_assert_eq!(get_current_context(wgl(&mut driver), ()).unwrap().value, context);
        prop_assert_eq!(get_current_dc(wgl(&mut driver), ()).unwrap().value, dc);
        add_swap_hint_rect(wgl(&mut driver), (Coord(x), Coord(0), Extent(1), Extent(1))).unwrap();
        let other = created(&mut driver);
        prop_assert_eq!(copy_context(wgl(&mut driver), (Hglrc(context), Hglrc(other), GlBits(0))).map(|answer| answer.value).ok(), Some(1));
        prop_assert_eq!(share_lists(wgl(&mut driver), (Hglrc(context), Hglrc(other))).unwrap().value, 1);
        prop_assert_eq!(delete_context(wgl(&mut driver), (Hglrc(context),)).unwrap().value, 1);
        prop_assert_eq!(get_current_context(wgl(&mut driver), ()).unwrap().value, 0);
    }

    /// 答えは、値と最後のエラーをそのまま持つ。
    #[test]
    fn an_answer_keeps_its_value(value in any::<u32>()) {
        let quiet = reply(Answer::quiet(value));
        prop_assert!(quiet.value == value && quiet.error.is_none());
        let failed = reply(Answer::fail(Refused::Busy));
        prop_assert_eq!(failed.error, Some(win_error(Refused::Busy)));
        prop_assert!(matches!(unmeasured(Unmeasured::ShareWithItself), sake_winapi::step::Halt::Refused(_)));
    }
}
