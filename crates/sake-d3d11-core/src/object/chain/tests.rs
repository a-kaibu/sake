//! 鎖の方法の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DxgiFormat, Flags, Hwnd, Number, Span};
use kome::{Deadline, Instant};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation, Step};

use super::founding::{Backing, CreateSwapChain, CreateSwapChainForHwnd, Making, chain_buffer, settled};
use super::resizing::{ResizeBuffers, Resizing};
use super::showing::{Present, Presenter, Presenting, ResizeTarget};
use super::{Screen, Seen};
use crate::lives::Objects;
use crate::object::Kind;
use crate::object::testing::{OUT, THIS, a_device, a_swap_chain, memory, table, watching};
use crate::watches::Watches;

/// 装置の面。
const DEVICE: u32 = 0x5000;

/// 説明の番地。
const DESC: u32 = 0x3100;

/// 工場を面 [`THIS`]、装置を面 [`DEVICE`] に持つ表。
fn parents() -> Objects<Kind> {
    let mut objects = table(Kind::Factory { first: true, watches: Watches::default() });
    let adapter = objects.place(Kind::Adapter { index: 0, watches: Default::default() }, Vec::new(), Vec::new()).expect("アダプタ");
    let device = objects.place(a_device(), vec![adapter], Vec::new()).expect("装置");
    objects.show(device, crate::faces::Face::Main, DEVICE).expect("面");
    objects
}

/// 起点の 64 Hz の Present の状態。
fn presenter<'a>(objects: &'a mut Objects<Kind>, bytes: &'a mut sake_ordered::BTreeMap<u32, u8>) -> Presenter<'a> {
    Presenter { watching: watching(objects, bytes), now: Instant::ZERO, refresh: 64 }
}

proptest! {
    #[test]
    fn a_present_waits_for_the_retrace(interval in 0u32..=4) {
        let mut objects = a_swap_chain([2, 2]);
        let mut bytes = memory(0);
        let asked = Present::start(presenter(&mut objects, &mut bytes), (ComObject(THIS), Number(interval), Flags(0)));
        let Ok(Step::Ask(Screen::Face(_), next)) = asked else { return Err(TestCaseError::fail("窓を尋ねない")) };
        let seen = Seen::Window { visible: false, size: [2, 2] };
        let after = Present::resume(presenter(&mut objects, &mut bytes), next, seen);
        // 写す出し方の隠れた窓は、出した画面が見える帰線まで待つ。
        let until = match after {
            Ok(Step::Ask(Screen::Wait(wait), Presenting::Waiting)) => Some(wait.deadline),
            Ok(Step::Done(_)) => None,
            _ => return Err(TestCaseError::fail("待ちでも答えでもない")),
        };
        let retrace = u64::from(interval).saturating_mul(15_625_000);
        prop_assert_eq!(until, (interval != 0).then(|| Deadline::At(Instant::from_nanos(retrace))));
    }

    #[test]
    fn a_back_buffer_is_blank(width in 1u32..32, height in 1u32..32) {
        let buffer = chain_buffer(Backing { size: [width, height], format: 0x1C, bind: 0x20, samples: 1 });
        let bytes = buffer.ok().and_then(|buffer| buffer.allocation()).map(|len| len >= width.saturating_mul(height).saturating_mul(4));
        prop_assert_eq!(bytes, Some(true));
    }

    #[test]
    fn settling_fills_a_zero_size(wide in 1u32..64, high in 1u32..64) {
        let desc = [0, 0, 0x1C, 0, 1, 0, 0x20, 1, 0, 0, 0, 0];
        let made = settled(desc, 0, [wide, high]).map(|made| made.map(|desc| [desc[0], desc[1]]));
        prop_assert_eq!(made, Ok(Ok([wide, high])));
    }

    #[test]
    fn a_chain_is_founded_on_a_device(width in 1u32..32, windowed in 0u32..2) {
        let mut objects = parents();
        let mut bytes = memory(0);
        let words = [width, 8, 0, 1, 0x1C, 0, 0, 1, 0, 0x20, 1, 7, windowed, 0, 0];
        bytes.extend((DESC..).zip(words.iter().flat_map(|word| word.to_le_bytes())));
        let asked = CreateSwapChain::start(watching(&mut objects, &mut bytes), (ComObject(THIS), ComObject(DEVICE), Va::new(DESC), Va::new(OUT)));
        prop_assert!(asked.is_ok());
        if let Ok(Step::Ask(Screen::Face(Hwnd(7)), next)) = asked {
            let seen = Seen::Window { visible: true, size: [width, 8] };
            let founded = CreateSwapChain::resume(watching(&mut objects, &mut bytes), next, seen);
            let placed = matches!(founded, Ok(Step::Ask(Screen::Found { .. }, Making::Founded(..))));
            prop_assert!(placed);
        }
        let none = CreateSwapChainForHwnd::start(watching(&mut objects, &mut bytes), (ComObject(THIS), ComObject(0), Hwnd(7), Va::new(DESC), Va::new(0), ComObject(0), Va::new(OUT)));
        prop_assert!(matches!(none, Ok(Step::Done(_))));
    }

    #[test]
    fn only_a_fitting_window_is_shown(visible in any::<bool>(), wide in 1u32..3) {
        let mut objects = a_swap_chain([2, 2]);
        let mut bytes = memory(0);
        let asked = Present::start(presenter(&mut objects, &mut bytes), (ComObject(THIS), Number(0), Flags(0)));
        let Ok(Step::Ask(Screen::Face(_), next)) = asked else { return Err(TestCaseError::fail("窓を尋ねない")) };
        let seen = Seen::Window { visible, size: [wide, 2] };
        let shown = Present::resume(presenter(&mut objects, &mut bytes), next, seen);
        prop_assert!(shown.is_ok());
        let showing = matches!(shown, Ok(Step::Ask(Screen::Show { .. }, Presenting::Showing { .. })));
        prop_assert_eq!(showing, visible);
        let target = ResizeTarget::start(watching(&mut objects, &mut bytes), (ComObject(THIS), Va::new(0)));
        prop_assert!(matches!(target, Ok(Step::Done(_))));
    }

    #[test]
    fn resizing_keeps_zero_words(width in 0u32..4) {
        let mut objects = a_swap_chain([2, 2]);
        let mut bytes = memory(0);
        let args = (ComObject(THIS), Number(0), Span(width), Span(0), DxgiFormat(0), Flags(0));
        let Ok(Step::Ask(Screen::Face(_), next)) = ResizeBuffers::start(watching(&mut objects, &mut bytes), args) else { return Err(TestCaseError::fail("窓を尋ねない")) };
        let seen = Seen::Window { visible: false, size: [5, 6] };
        let step = ResizeBuffers::resume(watching(&mut objects, &mut bytes), next, seen);
        let Ok(Step::Ask(Screen::Replace { .. }, Resizing::Replaced { desc, .. })) = step else { return Err(TestCaseError::fail("裏の面を替えない")) };
        prop_assert_eq!([desc[0], desc[1], desc[2]], [if width == 0 { 5 } else { width }, 6, 0x1C]);
    }
}
