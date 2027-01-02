//! 重ねるウィンドウの指定の関数の性質。

use proptest::prelude::*;
use sake_gdi32_core::windowed::layered::{Blend, Seen};
use sake_gdi32_core::windowed::{Reach, WindowSurfaces};
use sake_geom::Rect;
use sake_host::screen::{Screen, Viewer};
use sake_winapi::args::{Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Ptr;
use sake_winapi::word::{FALSE, TRUE};

use super::{Reading, Setting, Table, get_attributes, relayer, set_attributes};
use crate::testing::{guest_of, memory_at, no_strays, windows_of};

const WINDOW: Hwnd = Hwnd(2);

fn surfaces_of(layered: bool) -> WindowSurfaces {
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    surfaces.open(WINDOW, None, Rect { left: 0, top: 0, right: 2, bottom: 1 }, Reach::Shown);
    surfaces.layer(WINDOW, layered);
    surfaces
}

proptest! {
    /// 重ねるいちばん上のウィンドウだけが指定を持ち、他は理由を残して FALSE。
    #[test]
    fn only_layered_top_windows_keep_attributes(layered in any::<bool>(), known in any::<bool>(), flags in 0..8u32) {
        let windows = windows_of(&[(WINDOW, 1)]);
        let mut surfaces = surfaces_of(layered);
        let mut outputs = Vec::new();
        let mut windows = windows;
        let thread = windows.get(&WINDOW).map(|window| window.thread).ok_or_else(|| TestCaseError::fail("window"))?;
        let view = Setting { windows: &mut windows, strays: no_strays(), thread, surfaces: &mut surfaces, viewer: Viewer { now: kome::Instant::ZERO, outputs: &mut outputs } };
        let hwnd = if known { WINDOW } else { Hwnd(0x1234) };
        let answer = set_attributes(view, (hwnd, Number(0), Number(0), Number(flags)));
        let want = match (known, layered, flags < 4) {
            (false, ..) => (FALSE, Some(WinError::INVALID_WINDOW_HANDLE)),
            (true, true, true) => (TRUE, None),
            (true, ..) => (FALSE, Some(WinError::INVALID_PARAMETER)),
        };
        prop_assert!(matches!(&answer, Ok(answer) if (answer.value, answer.error) == want), "{:?}", answer.map(|answer| (answer.value, answer.error)));
    }

    /// 置いた指定は読むと同じ値で、置く前は何も書かず FALSE。
    #[test]
    fn a_set_attribute_is_read_back(key in any::<u32>(), alpha in any::<u32>(), flags in 0..4u32) {
        let windows = windows_of(&[(WINDOW, 1)]);
        let thread = windows.get(&WINDOW).map(|window| window.thread).ok_or_else(|| TestCaseError::fail("window"))?;
        let mut held = windows_of(&[(WINDOW, 1)]);
        let table = Table { windows: &windows, strays: no_strays(), thread };
        let mut surfaces = surfaces_of(true);
        let mut memory = memory_at(0x100, &[]);
        let outs = (WINDOW, Ptr::new(0x100), Ptr::new(0x104), Ptr::new(0x108));
        let before = get_attributes(Reading { table, surfaces: &surfaces, guest: guest_of(&mut memory) }, outs);
        prop_assert!(matches!(before, Ok(answer) if answer.value == FALSE && answer.error.is_none()));
        let mut outputs = Vec::new();
        let setting = Setting { windows: &mut held, strays: no_strays(), thread, surfaces: &mut surfaces, viewer: Viewer { now: kome::Instant::ZERO, outputs: &mut outputs } };
        prop_assert!(matches!(set_attributes(setting, (WINDOW, Number(key), Number(alpha), Number(flags))), Ok(answer) if answer.value == TRUE));
        let after = get_attributes(Reading { table, surfaces: &surfaces, guest: guest_of(&mut memory) }, outs);
        prop_assert!(matches!(after, Ok(answer) if answer.value == TRUE));
        let want = Blend::default().with(Blend { key, alpha: alpha.to_le_bytes()[0], flags });
        let read = |at: u32, count: u32| (at..at.saturating_add(count)).map(|at| memory.get(&at).copied()).collect::<Option<Vec<u8>>>();
        prop_assert_eq!(read(0x100, 4), Some(want.key.to_le_bytes().to_vec()));
        prop_assert_eq!(read(0x104, 2), Some(vec![want.alpha, 0xAA]));
        prop_assert_eq!(read(0x108, 4), Some(want.flags.to_le_bytes().to_vec()));
    }

    /// 重ねるかが変わると指定は無くなり、同じままなら何も変えない。
    #[test]
    fn a_restyled_window_forgets_its_attributes(layered in any::<bool>(), asked in any::<bool>(), alpha in any::<u8>()) {
        let mut windows = windows_of(&[(WINDOW, 1)]);
        let mut surfaces = surfaces_of(layered);
        surfaces.blend(WINDOW, Blend { key: 0, alpha, flags: 2 });
        let held = surfaces.layering(WINDOW);
        prop_assert_eq!(relayer(&mut windows, &mut surfaces, WINDOW, asked), layered != asked);
        prop_assert_eq!(surfaces.layering(WINDOW), if layered == asked { held } else if asked { Seen::Unset } else { Seen::Plain });
    }
}
