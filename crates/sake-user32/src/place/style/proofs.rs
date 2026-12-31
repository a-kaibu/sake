//! SetWindowLongA の GWL_STYLE の書き換えの証明。

/// SetWindowLongA の GWL_STYLE は、同じ様式か、見えるメニューつきの題名のあるウィンドウの WS_POPUP だけの変化をビットの変化とし、
/// メニューも子も無い見える題名のあるウィンドウの WS_VISIBLE だけの変化を隠すとする。隠れたメニューつきのポップアップの
/// 枠を全て除く変化もビットの変化。隠れた持ち主のあるポップアップを子の様式にする変化はビットの変化、隠れた親の中の子に WS_VISIBLE を足す変化は見せる。他は拒む。題名の欄が無くなれば WS_EX_WINDOWEDGE だけが落ちる。任意の様式。
#[kani::proof]
#[kani::unwind(5)]
fn user_style_rewrite() {
    let [old, new]: [u32; 2] = kani::any();
    let [visible, menu, children]: [bool; 3] = kani::any();
    use sake_user32_core::{restyle::{Change, Standing, StyleRewrite, Tie, style_rewrite}, template::Styles};
    let tie = match kani::any::<u8>() {
        0 => Tie::Owned,
        1 => Tie::UnseenChild,
        _ => Tie::Other,
    };
    let titled = visible && old & 0x00C0_0000 == 0x00C0_0000 && old & 0x4000_0000 == 0;
    let bared = !visible && menu && old & 0xC0CB_0000 == 0x80CB_0000 && new == old - 0x00CB_0000;
    let adopted = !visible && !menu && tie == Tie::Owned && old & 0x80C0_0000 == 0x80C0_0000 && old & 0x4000_0000 == 0 && new == 0x4400_0000;
    let shown = !visible && !menu && tie == Tie::UnseenChild && old == 0x4400_0000 && new == 0x5000_0000;
    let expected = if old == new || (old ^ new == 0x8000_0000 && titled && menu) || bared || adopted {
        Some(StyleRewrite::Bits)
    } else if shown {
        Some(StyleRewrite::Show)
    } else if old ^ new == 0x1000_0000 && titled && !menu && !children {
        Some(StyleRewrite::Hide)
    } else {
        None
    };
    assert_eq!(style_rewrite(Change { old, new }, Standing { visible, menu, children, tie }), expected);
    let ex_style: u32 = kani::any();
    let kept = sake_user32_core::restyle::edge_kept(Styles { style: new, ex_style });
    assert_eq!(ex_style ^ kept, if new & 0x00C0_0000 == 0x00C0_0000 { 0 } else { ex_style & 0x100 });
}
