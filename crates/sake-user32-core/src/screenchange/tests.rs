//! どの呼び出しでも成り立つ性質の試験。

use sake_geom::Size;
use std::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_host::screen::Screen;
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Operation as _, Step};

use super::{ChangeDisplaySettingsA, ChangeDisplaySettingsExA, ChangeDisplaySettingsExW, ChangeDisplaySettingsW, Monitor, Tops, View};
use crate::screenmode::Screens;

/// 試験のメモリを持つプロセス。
const INSTANCE: InstanceId = InstanceId::new(1);
const AT: u32 = 0x1000;

/// 1024x768 で始まり、800x600 だけを測った画面。
struct Fake<'a> {
    now: &'a mut Size<u32>,
    tops: Tops,
}

impl Monitor for Fake<'_> {
    fn screens(&self) -> Screens {
        Screens { now: *self.now, home: Size { width: 1024, height: 768 } }
    }

    fn measured(&self, size: Size<u32>) -> bool {
        size == (Size { width: 800, height: 600 }) || size == (Size { width: 1024, height: 768 })
    }

    fn tops(&self, _: ThreadId) -> Tops {
        self.tops
    }

    fn switch(&mut self, _: &mut WindowSurfaces, size: Size<u32>) {
        *self.now = size;
    }
}

/// `width`x`height` を求める DEVMODE のメモリ。
fn devmode(wide: bool, Size { width, height }: Size<u32>) -> BTreeMap<u32, u8> {
    let (whole, size_at, bits_at): (u32, u32, u32) = if wide { (220, 68, 168) } else { (156, 36, 104) };
    let mut memory: BTreeMap<u32, u8> = (AT..).take(220).map(|at| (at, 0)).collect();
    for (offset, value) in [(size_at, whole), (size_at.saturating_add(4), 0x0018_0000), (bits_at.saturating_add(4), width), (bits_at.saturating_add(8), height)] {
        for (at, byte) in (AT.saturating_add(offset)..).zip(u32::to_le_bytes(value)) {
            memory.insert(at, byte);
        }
    }
    memory
}

proptest! {
    /// 画面が変わるのは測った大きさへの CDS_FULLSCREEN だけで、WM_DISPLAYCHANGE は呼んだスレッドのウィンドウがある時だけ。
    #[test]
    fn switching_keeps_the_rules(which in 0u8..4, flags in 0u32..8, size in 0usize..3, top in any::<bool>()) {
        let size = [Size { width: 800, height: 600 }, Size { width: 640, height: 480 }, Size { width: 123, height: 45 }][size];
        let wide = which % 2 == 1;
        let mut memory = devmode(wide, size);
        let mut now = Size { width: 1024, height: 768 };
        let tops = if top { Tops::One { hwnd: Hwnd(2), own: true, visible: false } } else { Tops::Empty };
        let mut fake = Fake { now: &mut now, tops };
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        let thread = ThreadId::saved(1, NonZeroU32::MIN, INSTANCE);
        let view = View { monitor: &mut fake, surfaces: &mut surfaces, thread, wide_program: false, guest: Guest::sole(&mut memory) };
        let (devmode, flags, nothing) = (Va::new(AT), Flags(flags), Va::new(0));
        let step = match which {
            0 => ChangeDisplaySettingsA::start(view, (devmode, flags)),
            1 => ChangeDisplaySettingsW::start(view, (devmode, flags)),
            2 => ChangeDisplaySettingsExA::start(view, (nothing, devmode, Hwnd(0), flags, nothing)),
            _ => ChangeDisplaySettingsExW::start(view, (nothing, devmode, Hwnd(0), flags, nothing)),
        };
        let switched = flags.0 == 4 && size == (Size { width: 800, height: 600 });
        prop_assert_eq!(now, if switched { Size { width: 800, height: 600 } } else { Size { width: 1024, height: 768 } });
        match step {
            Ok(Step::Ask(announce, answer)) => {
                prop_assert!(switched && top);
                prop_assert_eq!((announce.size, answer.value), (0x0258_0320, 0));
            }
            Ok(Step::Done(answer)) => prop_assert_eq!(answer.value == 0, (switched && !top) || (flags.0 & 2 != 0 && size != (Size { width: 123, height: 45 }))),
            Err(_) => prop_assert!(!switched),
        }
    }
}
