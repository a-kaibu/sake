use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn overlapped_windows_keep_clipping_siblings(value in any::<u32>()) {
        prop_assert_eq!(kept_style(value, true), value);
        prop_assert_eq!(kept_style(value, false), value | WS_CLIPSIBLINGS);
    }

    #[test]
    fn only_measured_rewrites_are_taken(old in any::<u32>(), new in any::<u32>(), visible: bool, menu: bool, children: bool, tie in prop_oneof![Just(Tie::Owned), Just(Tie::UnseenChild), Just(Tie::Other)]) {
        let standing = Standing { visible, menu, children, tie };
        prop_assert_eq!(style_rewrite(Change { old, new: old }, standing), Some(StyleRewrite::Bits));
        let found = style_rewrite(Change { old, new }, standing);
        if old != new && old & WS_CAPTION != WS_CAPTION {
            prop_assert_eq!(found, None);
        }
        let shown = (old & !(WS_CHILD | WS_VISIBLE)) | WS_CAPTION | WS_VISIBLE;
        let lone = Standing { visible: true, menu: false, children: false, tie };
        prop_assert_eq!(style_rewrite(Change { old: shown, new: shown ^ WS_VISIBLE }, lone), Some(StyleRewrite::Hide));
    }

    #[test]
    fn a_hidden_popup_becomes_a_child(low in any::<u16>(), children: bool, tie in prop_oneof![Just(Tie::Owned), Just(Tie::UnseenChild), Just(Tie::Other)]) {
        let standing = Standing { visible: false, menu: false, children, tie };
        let popup = WS_POPUP | WS_CAPTION | u32::from(low);
        let found = style_rewrite(Change { old: popup, new: WS_CHILD | WS_CLIPSIBLINGS }, standing);
        prop_assert_eq!(found, matches!(tie, Tie::Owned).then_some(StyleRewrite::Bits));
        let found = style_rewrite(Change { old: WS_CHILD | WS_CLIPSIBLINGS, new: WS_CHILD | WS_VISIBLE }, standing);
        prop_assert_eq!(found, matches!(tie, Tie::UnseenChild).then_some(StyleRewrite::Show));
    }

    #[test]
    fn a_hidden_child_drops_the_tool_bits(rest in any::<u32>(), style in any::<u32>()) {
        let (old, new) = (rest | 0x0001_0080, rest & !0x0001_0080);
        let hidden = style & (WS_CHILD | WS_VISIBLE) == WS_CHILD;
        prop_assert_eq!(child_rewrite(Change { old, new }, style), hidden.then_some(ExStyles { told: new, stored: new }));
        prop_assert_eq!(child_rewrite(Change { old, new: old }, style), None);
    }

    #[test]
    fn a_window_without_a_caption_loses_its_edge(style in any::<u32>(), ex_style in any::<u32>()) {
        let kept = edge_kept(Styles { style, ex_style });
        let captioned = style & WS_CAPTION == WS_CAPTION;
        prop_assert_eq!(kept, if captioned { ex_style } else { ex_style & !WS_EX_WINDOWEDGE });
    }

    #[test]
    fn extended_styles_change_only_accepted_bits(old in any::<u32>(), new in any::<u32>()) {
        if let Some(found) = ex_style_rewrite(Change { old, new }) {
            prop_assert_eq!(found.stored & !WS_EX_ACCEPTFILES, old & !WS_EX_ACCEPTFILES);
        }
        let same = ex_style_rewrite(Change { old, new: old });
        prop_assert!(same.is_some());
    }

    #[test]
    fn stacking_changes_only_the_topmost_bit(ex_style in any::<u32>(), front: bool) {
        let value = stacked_ex_style(ex_style, front);
        prop_assert_eq!(value & WS_EX_TOPMOST != 0, front);
        prop_assert_eq!(value & !WS_EX_TOPMOST, ex_style & !WS_EX_TOPMOST);
    }

    /// 縁の書き換えは、WS_EX_CLIENTEDGE の他が同じときだけ、渡した値のまま受ける。
    #[test]
    fn an_edge_rewrite_keeps_other_bits(old in any::<u32>(), edge in any::<bool>(), other in any::<bool>()) {
        let new = (old ^ if edge { 0x200 } else { 0 }) ^ u32::from(other);
        let found = edge_rewrite(Change { old, new });
        prop_assert_eq!(found, (!other).then_some(ExStyles { told: new, stored: new }));
    }
}
