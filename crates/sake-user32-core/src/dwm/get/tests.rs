//! dwmapi の読む関数と指定の性質。

use proptest::prelude::*;
use sake_geom::Rect;
use sake_winapi::args::{DataLength, EnumNumber, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::portable::{PtrDiff, SizeT};
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::super::{Composition, E_INVALIDARG, Framed, NC_POLICY, S_OK, WS_CHILD};
use super::super::{def_window_proc, enable_blur, enable_composition, extend_frame, flush, invalidate_iconic};
use super::{buttons, frame_bounds, get_window_attribute, is_composition_enabled, rendered};
use crate::styles::{WS_CAPTION, WS_SYSMENU, WS_THICKFRAME};
use crate::testing::{guest_of, memory_at, windows_of};
use crate::window::{DESKTOP, Family};
use crate::windows::Windows;

const TOP: Hwnd = Hwnd(8);
const CHILD: Hwnd = Hwnd(12);
const AT: u32 = 0x1000;

fn table() -> Windows {
    let mut windows = windows_of(&[(TOP, 1), (CHILD, 1)]);
    let child = windows.get_mut(CHILD).unwrap();
    child.style = WS_CHILD;
    child.family = Family::Child { parent: TOP, id: 0 };
    windows
}

/// 最上位が様式 `style` の、幅 `width`・高さ `height` のウィンドウの表。
fn styled(style: u32, width: i32, height: i32) -> Windows {
    let mut windows = table();
    let window = windows.get_mut(TOP).unwrap();
    window.style = style;
    window.ex_style = 0;
    window.window = Rect { left: 100, top: 50, right: width.saturating_add(100), bottom: height.saturating_add(50) };
    windows
}

fn styles() -> impl Strategy<Value = u32> {
    prop::sample::select(vec![0, WS_CAPTION, WS_CAPTION | WS_SYSMENU, WS_CAPTION | WS_THICKFRAME])
}

proptest! {
    /// 合成は止められず、いつも有効。NULL は最初の一回だけ最後のエラーを 0 にする。
    #[test]
    fn composition_is_always_on(action: u32) {
        let (mut windows, mut composition, mut memory) = (table(), Composition::default(), memory_at(AT, &[7]));
        macro_rules! view {
            () => {
                Framed { composition: &mut composition, windows: &mut windows, guest: guest_of(&mut memory) }
            };
        }
        prop_assert_eq!(enable_composition(view!(), (Number(action),)), Ok(Answer::new(S_OK)));
        prop_assert_eq!(flush(view!(), ()), Ok(Answer::new(S_OK)));
        prop_assert_eq!(is_composition_enabled(view!(), (Va::new(0),)), Ok(Answer::fail(WinError::SUCCESS, E_INVALIDARG)));
        prop_assert_eq!(is_composition_enabled(view!(), (Va::new(0),)), Ok(Answer::new(E_INVALIDARG)));
        prop_assert_eq!(is_composition_enabled(view!(), (Va::new(AT),)), Ok(Answer::new(S_OK)));
        let written = guest_of(&mut memory).read(Va::new(AT)).map(u32::from_le_bytes);
        prop_assert_eq!(written, Ok(TRUE));
    }

    /// 枠を描くのは見出しか太い枠の窓で、描かないと置けば描かない。
    #[test]
    fn the_frame_follows_the_style(style in styles(), disabled: bool) {
        let mut composition = Composition::default();
        if disabled {
            composition.attributes.insert((TOP, NC_POLICY), 1);
        }
        let framed = rendered(&composition, TOP, styled(style, 300, 200).get(&TOP).unwrap());
        prop_assert_eq!(framed.ok(), Some(!disabled && style & WS_CAPTION == WS_CAPTION));
        let thick = rendered(&Composition::default(), TOP, styled(WS_THICKFRAME, 300, 200).get(&TOP).unwrap());
        prop_assert!(thick.is_err());
    }

    /// ボタンの所は幅の中の右端にあり、枠を描かない窓では空。
    #[test]
    fn the_buttons_are_at_the_right_edge(style in styles(), width in 200..2000_i32, framed: bool) {
        let found = buttons(styled(style, width, 200).get(&TOP).unwrap(), framed);
        prop_assert!(found.is_ok());
        let found = found.unwrap_or(Rect { left: 1, top: 1, right: 0, bottom: 0 });
        prop_assert!(found.left <= found.right && found.right <= width);
        let empty = Rect { left: 0, top: 0, right: 0, bottom: 0 };
        prop_assert!(framed || found == empty);
    }

    /// 影を除いた枠はウィンドウの長方形の中で、上は同じ。
    #[test]
    fn the_frame_bounds_leave_the_shadow_out(style in styles(), width in 20..2000_i32, height in 20..2000_i32) {
        let windows = styled(style, width, height);
        let window = windows.get(&TOP).unwrap();
        let outer = window.window;
        let inside = frame_bounds(window).is_ok_and(|found| found.left >= outer.left && found.right <= outer.right && found.top == outer.top && found.bottom <= outer.bottom);
        prop_assert!(inside);
    }

    /// 最上位を隠すと自分は 1、子は 5。
    #[test]
    fn a_cloak_is_inherited(hidden: bool) {
        let (mut windows, mut composition, mut memory) = (table(), Composition::default(), memory_at(AT, &[9]));
        windows.set_cloaked(TOP, hidden);
        for (hwnd, want) in [(TOP, u32::from(hidden)), (CHILD, if hidden { 5 } else { 0 })] {
            let view = Framed { composition: &mut composition, windows: &mut windows, guest: guest_of(&mut memory) };
            let answer = get_window_attribute(view, (hwnd, EnumNumber(14), Va::new(AT), DataLength(4)));
            prop_assert_eq!(answer, Ok(Answer::new(S_OK)));
            let read = guest_of(&mut memory).read(Va::new(AT)).map(u32::from_le_bytes);
            prop_assert_eq!(read, Ok(want));
        }
    }

    /// 枠の指定は最上位のウィンドウだけが受け、無いハンドルは ERROR_INVALID_WINDOW_HANDLE。
    #[test]
    fn only_top_windows_take_frame_settings(hwnd in prop::sample::select(vec![TOP, CHILD, Hwnd(16)]), flags in 0..20_u32) {
        let (mut windows, mut composition, mut memory) = (table(), Composition::default(), memory_at(AT, &[flags, 0, 0, 0]));
        macro_rules! view {
            () => {
                Framed { composition: &mut composition, windows: &mut windows, guest: guest_of(&mut memory) }
            };
        }
        let missing = Answer::fail(WinError::INVALID_WINDOW_HANDLE, E_INVALIDARG);
        let extended = extend_frame(view!(), (hwnd, Va::new(AT)));
        let blurred = enable_blur(view!(), (hwnd, Ptr::new(AT.into())));
        let invalidated = invalidate_iconic(view!(), (hwnd,));
        if hwnd == TOP {
            prop_assert_eq!(extended, Ok(Answer::fail(WinError::SUCCESS, S_OK)));
            prop_assert_eq!(blurred, Ok(Answer::new(if (1..8).contains(&flags) { S_OK } else { E_INVALIDARG })));
            prop_assert_eq!(invalidated, Ok(Answer::new(S_OK)));
        } else if hwnd == CHILD {
            prop_assert_eq!(extended, Ok(Answer::new(E_INVALIDARG)));
            prop_assert_eq!(blurred, Ok(Answer::new(E_INVALIDARG)));
            prop_assert_eq!(invalidated, Ok(Answer::new(S_OK)));
        } else {
            prop_assert_eq!(extended, Ok(missing));
            prop_assert_eq!(blurred, Ok(missing));
            prop_assert_eq!(invalidated, Ok(missing));
        }
        prop_assert!(invalidate_iconic(view!(), (Hwnd(DESKTOP),)).is_err());
    }

    /// 0x400 より小さいメッセージは扱わず、上は断る。
    #[test]
    fn the_default_procedure_handles_nothing(message in 0..0x800_u32) {
        let (mut windows, mut composition, mut memory) = (table(), Composition::default(), memory_at(AT, &[]));
        let view = Framed { composition: &mut composition, windows: &mut windows, guest: guest_of(&mut memory) };
        let answer = def_window_proc(view, (TOP, EnumNumber(message), SizeT(0), PtrDiff(0), Ptr::new(AT.into())));
        prop_assert_eq!(answer.ok(), (message < 0x400).then_some(Answer::new(FALSE)));
    }

    /// 受け取り先か大きさが足りなければ E_INVALIDARG。最上位のウィンドウの枠の番号は 16 バイトが要り、置いた枠の指定は読み返せる。
    #[test]
    fn a_read_needs_a_receiver_of_the_size(attribute in prop::sample::select(vec![1_u32, 5, 9, 14, 20, 33]), size in 0..24_u32, given: bool, value in 1..5_u32) {
        let (mut windows, mut composition, mut memory) = (styled(WS_CAPTION | WS_SYSMENU, 300, 200), Composition::default(), memory_at(AT, &[0, 0, 0, 0]));
        composition.attributes.insert((TOP, 20), value);
        composition.attributes.insert((TOP, 33), value);
        let view = Framed { composition: &mut composition, windows: &mut windows, guest: guest_of(&mut memory) };
        let answer = get_window_attribute(view, (TOP, EnumNumber(attribute), Va::new(if given { AT } else { 0 }), DataLength(size)));
        let short = matches!(attribute, 5 | 9) && size < 16;
        let want = if !given || size < 4 { E_INVALIDARG } else if short { 0x8007_007a } else { S_OK };
        prop_assert_eq!(answer.map(|answer| answer.value), Ok(want));
        if want == S_OK && matches!(attribute, 20 | 33) {
            let read = guest_of(&mut memory).read(Va::new(AT)).map(u32::from_le_bytes);
            prop_assert_eq!(read, Ok(value));
        }
    }
}
