//! ボタンの押し方の移り変わりの性質。

use proptest::prelude::*;

use super::{Act, Around, Gesture, Press, gesture, release};
use crate::cases::User32Case;
use crate::control::{Hold, Kind};
use crate::look::Mark;

/// どの動きも作る。
fn gestures() -> impl Strategy<Value = Gesture> {
    prop_oneof![
        any::<bool>().prop_map(|inside| Gesture::Move { inside }),
        any::<bool>().prop_map(|inside| Gesture::LeftDown { inside }),
        Just(Gesture::LeftUp),
        any::<bool>().prop_map(|space| Gesture::KeyDown { space }),
        any::<bool>().prop_map(|space| Gesture::KeyUp { space }),
    ]
}

/// ボタンの種類。
fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![
        any::<bool>().prop_map(|default| Kind::PushButton { default }),
        (any::<bool>(), any::<bool>(), any::<bool>()).prop_map(|(automatic, checked, dot)| Kind::CheckBox { automatic, checked, mark: if dot { Mark::Dot } else { Mark::Tick } }),
        Just(Kind::OwnerButton),
    ]
}

/// 押し方の移り変わりを、すること (`acts`) から進める (BM_SETSTATE は形を、捕まえは捕まえ方を替える)。
fn after(press: Press, acts: &[Act]) -> Press {
    acts.iter().fold(press, |press, act| match *act {
        Act::Capture(hold) => Press { hold: Some(hold), ..press },
        Act::SetState(pressed) => Press { pressed, ..press },
        Act::Release => Press { hold: None, ..press },
        Act::Focus | Act::SetCheck(_) | Act::UncheckOthers | Act::CaptureChanged | Act::Clicked => press,
    })
}

proptest! {
    /// 見える使えるボタンは、捕まえと解放が対になり、捕まえている間に押し始めは起きず、知らせは押した形の解放だけ。
    #[test]
    fn every_gesture_follows_the_capture(kind in kinds(), steps in prop::collection::vec(gestures(), 0..12)) {
        let around = Around { shown: true, enabled: true, captured_elsewhere: false };
        let mut press = Press { pressed: false, hold: None };
        for step in steps {
            let before = press;
            let Ok(acts) = gesture(&kind, press, around, step) else {
                prop_assert!(before.hold.is_some(), "捕まえていないボタンは断らない");
                continue;
            };
            press = after(press, &acts);
            let captures = acts.iter().filter(|act| matches!(act, Act::Capture(_))).count();
            prop_assert!(captures == 0 || before.hold.is_none());
            prop_assert_eq!(acts.contains(&Act::Release), acts.contains(&Act::CaptureChanged));
            prop_assert!(!acts.contains(&Act::Clicked) || before.pressed && before.hold.is_some());
        }
    }

    /// 見えないボタンと使えないボタンは、マウスの移動の他を断る。
    #[test]
    fn hidden_and_disabled_buttons_refuse(kind in kinds(), step in gestures(), shown in any::<bool>()) {
        let around = Around { shown, enabled: false, captured_elsewhere: false };
        let outcome = gesture(&kind, Press { pressed: false, hold: None }, around, step);
        match step {
            Gesture::Move { .. } => prop_assert_eq!(outcome, Ok(Vec::new())),
            Gesture::LeftDown { .. } | Gesture::LeftUp | Gesture::KeyDown { .. } | Gesture::KeyUp { .. } => {
                let case = if shown { User32Case::DisabledButtonPress } else { User32Case::HiddenButtonClick };
                prop_assert_eq!(outcome, Err(case));
            }
        }
    }

    /// 解放の知らせと状態の戻しは押した形のときだけ。自動のチェックボックスは四角なら印を反転し、丸は付けて他を外す。
    #[test]
    fn a_release_notifies_only_from_the_pressed_shape(kind in kinds(), pressed in any::<bool>()) {
        let acts = release(&kind, pressed);
        prop_assert_eq!(acts.contains(&Act::Clicked), pressed);
        prop_assert_eq!(acts.contains(&Act::SetState(false)), pressed);
        let check = match kind {
            Kind::CheckBox { automatic: true, checked, mark: Mark::Tick } if pressed => Some(!checked),
            Kind::CheckBox { automatic: true, mark: Mark::Dot, .. } if pressed => Some(true),
            Kind::TextStatic | Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::Progress { .. } | Kind::RichEdit { .. } | Kind::MessageText | Kind::ThemedProgress { .. } | Kind::OwnerButton | Kind::ScrollBar { .. } | Kind::ListBox { .. } => None,
        };
        let sent = acts.iter().find_map(|act| match act {
            Act::SetCheck(next) => Some(*next),
            Act::Capture(_) | Act::Focus | Act::SetState(_) | Act::UncheckOthers | Act::Release | Act::CaptureChanged | Act::Clicked => None,
        });
        prop_assert_eq!(sent, check);
        prop_assert_eq!(acts.contains(&Act::UncheckOthers), pressed && matches!(kind, Kind::CheckBox { automatic: true, mark: Mark::Dot, .. }));
        prop_assert_eq!(after(Press { pressed, hold: Some(Hold::Mouse) }, &acts), Press { pressed: false, hold: None });
    }
}
