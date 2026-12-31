//! コントロールの種類だけで決まる振る舞いの性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::class::SystemClass;
use super::kind::{Kind, combo_edit_style, plain_edit};
use super::style::{CBS_AUTOHSCROLL, COMBO_EDIT_STYLE, ES_AUTOHSCROLL, WS_EX_STATICEDGE};
use crate::look::Mark;
use crate::progress::Bar;
use crate::selection::Selection;
use crate::template::Styles;

/// 全ての種類 (ScrollBar の他)。
fn kinds() -> Vec<Kind> {
    vec![
        Kind::TextStatic,
        Kind::ImageStatic { image: 0 },
        Kind::IconStatic { icon: 0 },
        Kind::EtchedStatic { vertical: false },
        Kind::FrameStatic,
        Kind::PushButton { default: false },
        Kind::CheckBox { automatic: false, checked: false, mark: Mark::Tick },
        Kind::CheckBox { automatic: true, checked: false, mark: Mark::Dot },
        Kind::GroupBox,
        Kind::Edit { multiline: false, in_combo: false, selection: Selection::default() },
        Kind::Edit { multiline: true, in_combo: false, selection: Selection::default() },
        Kind::Progress { low: 0, high: 100, pos: 0 },
        Kind::RichEdit { limit: 0x7FFF, whole: false },
        Kind::MessageText,
        Kind::ThemedProgress { bar: Box::new(Bar::NEW) },
        Kind::OwnerButton,
    ]
}

proptest! {
    /// どの種類も、フォントを覚えるか・作ると残るエラー・丸の印・一行の Edit の判定が種類の表のとおり。
    #[test]
    fn kinds_behave_as_their_table(at in 0usize..16, style in any::<u32>(), ex_style in any::<u32>()) {
        let all = kinds();
        let Some(kind) = all.get(at) else { return Ok(()) };
        let ignores_font = matches!(kind, Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::RichEdit { .. });
        prop_assert_eq!(kind.takes_font(), !ignores_font);
        let left = match kind {
            Kind::Progress { .. } | Kind::ThemedProgress { .. } => Some(WinError::INVALID_HANDLE),
            Kind::RichEdit { .. } => Some(WinError::ACCESS_DENIED),
            Kind::TextStatic | Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::EtchedStatic { .. } | Kind::FrameStatic | Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::MessageText | Kind::OwnerButton | Kind::ScrollBar { .. } | Kind::ListBox { .. } => None,
        };
        prop_assert_eq!(kind.created_error(), left);
        prop_assert_eq!(kind.is_radio(), matches!(kind, Kind::CheckBox { mark: Mark::Dot, .. }));
        let single = matches!(kind, Kind::Edit { multiline: false, in_combo: false, .. });
        let plain = single && style & 0xFFFF & !ES_AUTOHSCROLL == 0 && ex_style & WS_EX_STATICEDGE == 0;
        prop_assert_eq!(plain_edit(kind, Styles { style, ex_style }), plain);
    }

    /// コンボボックスの中の Edit の様式は、CBS_AUTOHSCROLL のときだけ ES_AUTOHSCROLL を足す。
    #[test]
    fn the_combo_edit_scrolls_with_its_combo(style in any::<u32>()) {
        let extra = if style & CBS_AUTOHSCROLL == 0 { 0 } else { ES_AUTOHSCROLL };
        prop_assert_eq!(combo_edit_style(style), COMBO_EDIT_STYLE | extra);
    }

    /// 追加のバイト数があるのはダイアログと comctl32 の帯とタブと RICHEDIT だけ。
    #[test]
    fn only_the_containers_have_extra_bytes(at in 0usize..6) {
        let cases = [(SystemClass::Dialog, 30), (SystemClass::Toolbar, 4), (SystemClass::RichEdit, 4), (SystemClass::Button, 0), (SystemClass::Edit, 0), (SystemClass::ScrollBar, 0)];
        let Some(&(class, extra)) = cases.get(at) else { return Ok(()) };
        prop_assert_eq!(class.window_extra(), extra);
    }
}
