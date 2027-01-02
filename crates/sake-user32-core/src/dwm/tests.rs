use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, EnumNumber, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{COLOR, Composition, DwmapiCase, E_HANDLE, E_INVALIDARG, Framed, WS_CHILD, get_colorization_color, set_window_attribute};
use crate::testing::{guest_of, memory_at, windows_of};
use crate::window::DESKTOP;

const VALUE: u32 = 0x1000;
/// 最上位のウィンドウ、子のウィンドウ、表に無い値。
const TOP: u32 = 8;
const CHILD: u32 = 12;
const MISSING: u32 = 16;

fn ask(hwnd: u32, attribute: u32, value: u32, at: u32, size: u32) -> Result<Answer, Halt> {
    let mut windows = windows_of(&[(Hwnd(TOP), 1), (Hwnd(CHILD), 1)]);
    windows.get_mut(Hwnd(CHILD)).unwrap().style = WS_CHILD;
    let mut memory = memory_at(VALUE, &[value]);
    set_window_attribute(Framed { composition: &mut Composition::default(), windows: &mut windows, guest: guest_of(&mut memory) }, (Hwnd(hwnd), EnumNumber(attribute), Va::new(at), DataLength(size)))
}

fn hwnds() -> impl Strategy<Value = u32> {
    prop_oneof![Just(TOP), Just(CHILD), Just(MISSING), Just(DESKTOP)]
}

proptest! {
    /// 値の番地と大きさ、番号の順に、ウィンドウを見る前に確かめる。
    #[test]
    fn the_arguments_are_checked_before_the_window(hwnd in hwnds(), attribute in 0_u32..60, value: u32, given: bool, size in 0_u32..8) {
        let answer = ask(hwnd, attribute, value, if given { VALUE } else { 0 }, size);
        if !given || size < 4 {
            prop_assert_eq!(answer, Ok(Answer::new(E_INVALIDARG)));
        } else if attribute > 40 || (hwnd == DESKTOP && attribute != 20) {
            prop_assert_eq!(answer, Err(Halt::Refused(DwmapiCase::UnmeasuredAttribute.into())));
        } else {
            // 最上位でないウィンドウには何も置けない。値の中身で答えの変わる番号は、角の丸め方だけ。
            prop_assert!(hwnd == TOP || answer.as_ref().is_ok_and(|answer| answer.value != 0));
            prop_assert!(attribute == 33 || answer == ask(hwnd, attribute, 0, VALUE, size));
        }
    }

    /// 最上位のウィンドウに置ける番号は、他のウィンドウでは無効なハンドルになる。
    #[test]
    fn a_settable_attribute_needs_a_top_window(hwnd in prop_oneof![Just(CHILD), Just(MISSING)], attribute in 0_u32..=40, value in 0_u32..=4) {
        if ask(TOP, attribute, value, VALUE, 4) == Ok(Answer::new(0)) {
            prop_assert_eq!(ask(hwnd, attribute, value, VALUE, 4).map(|answer| answer.value), Ok(E_HANDLE));
        }
    }

    /// 二つの受け取り先のどちらかが NULL なら何も書かない。
    #[test]
    fn both_receivers_are_needed(color: bool, opaque: bool) {
        let mut memory: BTreeMap<u32, u8> = (0x1000..0x1004).chain(0x2000..0x2004).map(|at| (at, 0xAA)).collect();
        let at = |given: bool, at: u32| Va::new(if given { at } else { 0 });
        let answer = get_colorization_color(Guest::sole(&mut memory), (at(color, 0x1000), at(opaque, 0x2000)));
        prop_assert_eq!(answer, Ok(Answer::new(if color && opaque { 0 } else { E_INVALIDARG })));
        prop_assert_eq!(memory.values().all(|&byte| byte == 0xAA), !(color && opaque));
        if color && opaque {
            prop_assert_eq!(Guest::sole(&mut memory).read(Va::new(0x1000)).map(u32::from_le_bytes), Ok(COLOR));
        }
    }
}
