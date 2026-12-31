//! 描き方の判断の性質。

use proptest::prelude::*;

use super::{ColorAsk, Part, Seen, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, color_ask, measured};
use crate::cases::User32Case;
use crate::control::Kind;
use crate::look::Mark;
use crate::selection::Selection;
use crate::styles::WS_DISABLED;
use crate::template::Styles;

/// 描き方の違う種類。
fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![
        Just(Kind::TextStatic),
        Just(Kind::GroupBox),
        Just(Kind::FrameStatic),
        Just(Kind::OwnerButton),
        (0u32..2).prop_map(|image| Kind::ImageStatic { image }),
        any::<bool>().prop_map(|default| Kind::PushButton { default }),
        any::<bool>().prop_map(|checked| Kind::CheckBox { automatic: true, checked, mark: Mark::Tick }),
        (any::<bool>(), any::<bool>()).prop_map(|(multiline, in_combo)| Kind::Edit { multiline, in_combo, selection: Selection::default() }),
        Just(Kind::Progress { low: 0, high: 100, pos: 0 }),
    ]
}

/// 様式。WS_DISABLED と SS_* と ES_* の下位を散らす。
fn styles() -> impl Strategy<Value = Styles> {
    (0u32..0x20, any::<bool>()).prop_map(|(low, disabled)| Styles { style: low | if disabled { WS_DISABLED } else { 0 }, ex_style: 0 })
}

proptest! {
    /// 色の問いは、ボタンが WM_CTLCOLORBTN、他は使える入力欄だけが WM_CTLCOLOREDIT。部分は Edit の背景と文字か、全体か、無し。
    #[test]
    fn a_color_ask_matches_the_kind(kind in kinds(), styles in styles()) {
        let disabled = styles.style & WS_DISABLED != 0;
        match color_ask(&kind, styles) {
            Ok(ColorAsk { message, parts }) => {
                let button = matches!(kind, Kind::PushButton { .. } | Kind::OwnerButton);
                prop_assert_eq!(message == WM_CTLCOLORBTN, button);
                prop_assert!([WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC].contains(&message));
                let edit = matches!(kind, Kind::Edit { .. });
                prop_assert!(message != WM_CTLCOLOREDIT || !disabled && edit);
                prop_assert_eq!(parts == [Part::Back, Part::Text].as_slice(), edit);
            }
            Err(case) => {
                let expected = matches!(case, User32Case::DisabledControlPaint | User32Case::VisibleControlRepaint | User32Case::UnmeasuredControlFace);
                prop_assert!(expected);
            }
        }
    }

    /// 絵を測ってあるコンボボックスはフォーカスの無いものだけで、空の選択の Edit は使えるかフォーカスの無いもの。
    #[test]
    fn a_measured_picture_matches_the_kind(kind in kinds(), styles in styles(), focused in any::<bool>(), units in 0usize..4) {
        let enabled = styles.style & WS_DISABLED == 0;
        let found = measured(&kind, styles, Seen { focused, units });
        match kind {
            Kind::Edit { .. } => prop_assert_eq!(found, enabled || !focused),
            Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::TextStatic => prop_assert!(found),
            Kind::ImageStatic { image } => prop_assert_eq!(found, image != 0),
            Kind::OwnerButton | Kind::Progress { .. } => prop_assert!(!found),
            Kind::FrameStatic => prop_assert_eq!(found, crate::frames::painted(styles.style).is_some()),
            Kind::IconStatic { .. } | Kind::EtchedStatic { .. } | Kind::MessageText | Kind::ComboBox { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } | Kind::ScrollBar { .. } | Kind::ListBox { .. } => {}
        }
    }
}
