//! 名前付きの同期オブジェクトを作る関数と開く関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{AccessMask, Ansi, FromArg as _, Bool32, Flags, Number, TextIn, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::{Answer, Halt};

use super::*;
use crate::sync::named::Namespace;
use crate::sync::named::tests::World;

const NAME: u32 = 0x1000;
const TEXT: u32 = 0x2000;

type Result32 = core::result::Result<Answer, Halt>;

fn world() -> World {
    let mut world = World::default();
    world.bytes.put(NAME, b"thing\0");
    world.bytes.put(TEXT, &[b't', 0, b'h', 0, 0, 0]);
    world
}

fn nobody() -> SecurityIn {
    SecurityIn::narrow(Va::new(0))
}

/// 作った後に同じ名前を開くと、どちらもハンドルを返す。
fn made_and_opened(world: &mut World, made: Result32, opened: impl FnOnce(&mut World) -> Result32) {
    assert!(made.unwrap().value != 0);
    assert!(opened(world).unwrap().value != 0);
}

proptest! {
    #[test]
    fn each_creator_makes_an_object_its_opener_finds(manual in 0_u32..2, held in 0_u32..2, most in 1_u32..4) {
        let named = TextIn::<Ansi>::from_arg(NAME);
        let wide = TextIn::<Wide>::from_arg(TEXT);
        let access = AccessMask(0x0010_0000);
        let mut w = world();
        let made = create_event_a(&mut w, (nobody(), Bool32(manual), Bool32(0), named));
        made_and_opened(&mut w, made, |w| open_event_a(w, (access, Bool32(0), named)));
        let mut w = world();
        let made = create_event_w(&mut w, (nobody(), Bool32(manual), Bool32(0), wide));
        made_and_opened(&mut w, made, |w| open_event_w(w, (access, Bool32(0), wide)));
        let mut w = world();
        let made = create_event_ex_a(&mut w, (nobody(), named, Flags(manual), access));
        made_and_opened(&mut w, made, |w| open_event_a(w, (access, Bool32(0), named)));
        let mut w = world();
        let made = create_event_ex_w(&mut w, (nobody(), wide, Flags(manual), access));
        made_and_opened(&mut w, made, |w| open_event_w(w, (access, Bool32(0), wide)));
        let mut w = world();
        let made = create_mutex_a(&mut w, (nobody(), Bool32(held), named));
        made_and_opened(&mut w, made, |w| open_mutex_a(w, (access, Bool32(0), named)));
        let mut w = world();
        let made = create_mutex_w(&mut w, (nobody(), Bool32(held), wide));
        made_and_opened(&mut w, made, |w| open_mutex_w(w, (access, Bool32(0), wide)));
        let mut w = world();
        let made = create_mutex_ex_a(&mut w, (nobody(), named, Flags(held), access));
        made_and_opened(&mut w, made, |w| open_mutex_a(w, (access, Bool32(0), named)));
        let mut w = world();
        let made = create_mutex_ex_w(&mut w, (nobody(), wide, Flags(held), access));
        made_and_opened(&mut w, made, |w| open_mutex_w(w, (access, Bool32(0), wide)));
        let mut w = world();
        let made = create_semaphore_a(&mut w, (nobody(), Number(0), Number(most), named));
        made_and_opened(&mut w, made, |w| open_semaphore_a(w, (access, Bool32(0), named)));
        let mut w = world();
        let made = create_semaphore_w(&mut w, (nobody(), Number(0), Number(most), wide));
        made_and_opened(&mut w, made, |w| open_semaphore_w(w, (access, Bool32(0), wide)));
        let mut w = world();
        let made = create_semaphore_ex_a(&mut w, (nobody(), Number(0), Number(most), named, Flags(0), access));
        made_and_opened(&mut w, made, |w| open_semaphore_a(w, (access, Bool32(0), named)));
        let mut w = world();
        let made = create_semaphore_ex_w(&mut w, (nobody(), Number(0), Number(most), wide, Flags(0), access));
        made_and_opened(&mut w, made, |w| open_semaphore_w(w, (access, Bool32(0), wide)));
        let mut w = world();
        let made = create_waitable_timer_a(&mut w, (nobody(), Bool32(manual), named));
        made_and_opened(&mut w, made, |w| open_waitable_timer_a(w, (access, Bool32(0), named)));
        let mut w = world();
        let made = create_waitable_timer_w(&mut w, (nobody(), Bool32(manual), wide));
        made_and_opened(&mut w, made, |w| open_waitable_timer_w(w, (access, Bool32(0), wide)));
        let mut w = world();
        let made = create_waitable_timer_ex_a(&mut w, (nobody(), named, Flags(manual), access));
        made_and_opened(&mut w, made, |w| open_waitable_timer_a(w, (access, Bool32(0), named)));
        let mut w = world();
        let made = create_waitable_timer_ex_w(&mut w, (nobody(), wide, Flags(manual), access));
        made_and_opened(&mut w, made, |w| open_waitable_timer_w(w, (access, Bool32(0), wide)));
    }

    #[test]
    fn unknown_flags_are_refused(flags in 4_u32..) {
        let mut w = world();
        let named = TextIn::<Ansi>::from_arg(NAME);
        let refused = Answer::fail(WinError::INVALID_PARAMETER, 0);
        prop_assert_eq!(create_event_ex_a(&mut w, (nobody(), named, Flags(flags), AccessMask(1))), Ok(refused));
        prop_assert_eq!(create_mutex_ex_a(&mut w, (nobody(), named, Flags(flags), AccessMask(1))), Ok(refused));
        prop_assert_eq!(create_semaphore_ex_a(&mut w, (nobody(), Number(0), Number(1), named, Flags(flags), AccessMask(1))), Ok(refused));
        prop_assert!(w.handles().get(sake_winapi::args::Handle(4)).is_none());
    }
}
