use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::{Activation, Asked, Framing, Route, Seen, Shown, Surface, route};
use crate::cases::User32Case;

/// 呼び出しの後ろの窓 (TOP・BOTTOM・TOPMOST・NOTOPMOST と他)。
fn any_after() -> impl Strategy<Value = u32> {
    prop_oneof![Just(0u32), Just(1), Just(0xFFFF_FFFF), Just(0xFFFF_FFFE), any::<u32>()]
}

fn any_flags() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..0x200, any::<u32>()]
}

fn any_seen() -> impl Strategy<Value = Seen> {
    let shown = prop_oneof![Just(Shown::Visible), Just(Shown::Hidden)];
    let surface = prop_oneof![Just(Surface::Dialog), Just(Surface::Window)];
    let framing = prop_oneof![Just(Framing::Framed), Just(Framing::Frameless)];
    let activation = prop_oneof![Just(Activation::Behind), Just(Activation::OtherAppFront), Just(Activation::Own)];
    (shown, surface, any::<u32>(), proptest::option::of((1u32..4).prop_map(Hwnd)), framing, activation)
        .prop_map(|(shown, surface, style, owner, framing, activation)| Seen { shown, surface, style, owner, framing, activation })
}

proptest! {
    /// 行き先は、それぞれが求める窓の様子を満たすときだけ選ばれる。
    #[test]
    fn a_route_is_only_taken_when_the_window_allows_it(after in any_after(), flags in any_flags(), seen in any_seen()) {
        let visible = seen.shown == Shown::Visible;
        match route(Asked { after, flags }, seen) {
            Ok(Route::MoveDialog) => prop_assert!(seen.surface == Surface::Dialog && flags & 0x0001 != 0),
            Ok(Route::Reshape) => prop_assert!(visible && flags & !0x0013 == 0x0004),
            Ok(Route::MoveHidden { flags: taken }) => prop_assert!(!visible && taken == flags && flags & 0x0014 == 0x0014),
            Ok(Route::ReplacePopup(_)) => prop_assert!(flags == 0 && seen.style & 0x8000_0000 != 0 && after >= 0xFFFF_FFFE),
            Ok(Route::RaiseForm { owner }) => prop_assert!(visible && seen.owner == Some(owner) && after == 0 && flags == 3),
            Ok(Route::BringToTop(_)) => prop_assert!(after == 0 && seen.activation == Activation::Behind),
            Ok(Route::Reveal | Route::PlaceHidden(_)) => prop_assert_eq!(after, 0xFFFF_FFFE),
            Ok(Route::ShowBehind) => prop_assert!(!visible && seen.framing == Framing::Framed && seen.activation == Activation::OtherAppFront && after == 0xFFFF_FFFE),
            Ok(Route::PlaceFramed | Route::MoveShown | Route::ShowQuiet | Route::MakeTopmost | Route::Hide) => {}
            Err(case) => prop_assert!(matches!(case, User32Case::OtherZOrder | User32Case::OtherSetWindowPosFlags | User32Case::VisibleOrFrameless | User32Case::ForegroundOrActiveElsewhere)),
        }
    }

    /// 枠を描き直す旗と、活性にせずに見せる旗は、後ろの窓と窓の様子によらず同じ行き先。
    #[test]
    fn framed_and_quiet_shapes_do_not_depend_on_the_window(after in any_after(), seen in any_seen()) {
        prop_assert_eq!(route(Asked { after, flags: 0x0024 }, seen), Ok(Route::PlaceFramed));
        prop_assert_eq!(route(Asked { after, flags: 0x0057 }, seen), Ok(Route::ShowQuiet));
    }
}
