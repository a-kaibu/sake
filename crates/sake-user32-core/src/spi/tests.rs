//! SystemParametersInfo の性質。

use proptest::prelude::*;
use sake_host::screen::Screen;
use sake_winapi::encoding::Encoding;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::rules::{AnimationCall, AnimationShape, BorderForm, Borders, Saver, SaverCall, animation_shape, saver};
use super::{Once, Preparation, Request, View, area, structures, system_parameters_info, work_area};
use crate::accesskeys::AccessKeys;
use crate::testing::{guest_of, memory_at};

/// GetSystemMetrics と共にする準備の模型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Prepared {
    called: Once,
    sized: Once,
}

impl Preparation for Prepared {
    fn called(&self) -> Once {
        self.called
    }

    fn sized(&self) -> Once {
        self.sized
    }

    fn done(&mut self, sized: bool) {
        self.called = Once::Done;
        if sized {
            self.sized = Once::Done;
        }
    }
}

/// 出力先の番地。
const OUT: u32 = 0x1000;
/// 出力先を埋める語。
const FILL: u32 = 0xEEEE_EEEE;
/// SPI_GETWHEELSCROLLLINES (プロセスで最初の呼び出しに測った操作)。
const WHEEL: u32 = 0x68;

/// 一回の呼び出しの結果と、後の出力先と準備。
struct Made {
    answer: Result<Answer, Halt>,
    memory: BTreeMap<u32, u8>,
    once: Prepared,
}

fn run(memory: BTreeMap<u32, u8>, once: Prepared, request: Request) -> Made {
    let mut memory = memory;
    let mut once = once;
    let mut access = AccessKeys::default();
    let answer = {
        let guest: Guest<'_> = guest_of(&mut memory);
        system_parameters_info(View { once: &mut once, access: &mut access, screen: Screen::Xga, borders: Ok(BorderForm::Separate), guest }, request)
    };
    Made { answer, memory, once }
}

fn request(action: u32, param: u32, out: u32) -> Request {
    Request { encoding: Encoding::Ansi, action, param, out: Va::new(out), flags: 0 }
}

fn any_once() -> impl Strategy<Value = Once> {
    prop_oneof![Just(Once::Pending), Just(Once::Done), Just(Once::Unknown)]
}

proptest! {
    /// 止まる呼び出しは、出力先も準備も変えない。答える呼び出しは準備を済ませる。
    #[test]
    fn a_stopped_call_changes_nothing(action in 0u32..0x80, param in 0u32..16, size in 0u32..600, called in any_once(), sized in any_once(), wide in any::<bool>()) {
        let mut words = [FILL; 160];
        words[0] = size;
        let before = memory_at(OUT, &words);
        let once = Prepared { called, sized };
        let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
        let made = run(before.clone(), once, Request { encoding, ..request(action, param, OUT) });
        if made.answer.is_ok() {
            prop_assert_eq!(made.once.called, Once::Done);
        } else {
            prop_assert_eq!(&made.memory, &before);
            prop_assert_eq!(made.once, once);
        }
    }

    /// プロセスで最初の呼び出しは、測った操作だけを受けて最後のエラーを 0 にする。
    #[test]
    fn the_first_call_clears_the_last_error(param in Just(0u32), wide in any::<bool>()) {
        let once = Prepared { called: Once::Pending, sized: Once::Pending };
        let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
        let made = run(memory_at(OUT, &[FILL]), once, Request { encoding, ..request(WHEEL, param, OUT) });
        let answer = made.answer.map(|answer| answer.error);
        prop_assert_eq!(answer, Ok(Some(WinError::SUCCESS)));
        prop_assert_eq!(made.once, Prepared { called: Once::Done, sized: Once::Pending });
    }

    /// スクリーンセーバーの設定は、測った引数だけを受ける。
    #[test]
    fn saver_rules_accept_only_measured_arguments(action in 0u32..0x20, param in 0u32..8, null in any::<bool>(), flags in 0u32..8) {
        match saver(SaverCall { action, param, null, flags }) {
            Ok(None) => prop_assert!(action != 0x10 && action != 0x11),
            Ok(Some(Saver::Read)) => prop_assert!(action == 0x10 && param == 0 && !null && flags <= 3),
            Ok(Some(Saver::NoPlace)) => prop_assert!(action == 0x10 && param == 0 && null && flags == 0),
            Ok(Some(Saver::Accepted)) => prop_assert!(action == 0x11 && param <= 1 && flags & !2 == 0),
            Ok(Some(Saver::Refused)) => prop_assert!(action == 0x11 && param == 5 && flags & !2 == 0),
            Err(_) => prop_assert!(action == 0x10 || action == 0x11),
        }
    }

    /// SPI_GETANIMATION の形は cbSize と uiParam だけで決まる。
    #[test]
    fn the_animation_shape_depends_on_the_two_sizes(param in 0u32..12, size in 0u32..12) {
        let shape = animation_shape(AnimationCall { param, size });
        let expected = if size != 8 { AnimationShape::Refused } else if param == 8 { AnimationShape::Filled } else { AnimationShape::Zeroed };
        prop_assert_eq!(shape, expected);
    }

    /// 古い版の形にしても、二つの幅の和は変わらない。
    #[test]
    fn folding_keeps_the_total_width(border in 0u32..10_000, padded in 0u32..10_000) {
        let before = Borders { border, padded };
        let after = BorderForm::Folded.borders(before);
        prop_assert_eq!(after.padded, 0);
        prop_assert_eq!(after.border, border.saturating_add(padded));
        prop_assert_eq!(BorderForm::Separate.borders(before), before);
    }

    /// 作業の領域は画面の内側にあり、area は同じ大きさを返す。
    #[test]
    fn the_work_area_lies_inside_the_screen(screen in prop_oneof![Just(Screen::Vga), Just(Screen::Svga), Just(Screen::Xga), Just(Screen::Hd)]) {
        let sake_geom::Size { width, height } = screen.size();
        match work_area(screen) {
            None => prop_assert!(area(screen).is_none()),
            Some(work) => {
                prop_assert!(work.left >= 0 && work.top >= 0 && work.right <= width && work.bottom <= height);
                let sized = area(screen).map(|area| (area.work.width, area.work.height));
                prop_assert_eq!(sized, Some((work.right.saturating_sub(work.left), work.bottom.saturating_sub(work.top))));
            }
        }
    }

    /// 版ごとの構造は、先頭の cbSize がその版の構造の大きさ。
    #[test]
    fn the_structures_start_with_their_own_size(wide in any::<bool>()) {
        let encoding = if wide { Encoding::Wide } else { Encoding::Ansi };
        let made = structures(encoding);
        for words in [made.nonclient, made.icon_metrics] {
            let size = u32::try_from(words.len().saturating_mul(4)).unwrap_or_default();
            prop_assert_eq!(words.first().copied(), Some(size));
        }
        prop_assert_eq!(made.icon_title_font.len().saturating_mul(4), usize::try_from(made.font_size).unwrap_or_default());
    }
}
