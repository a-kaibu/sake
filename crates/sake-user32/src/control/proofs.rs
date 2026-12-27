//! システムのコントロールの手続きの規則の証明: 点滅、色の番号。

/// 次の点滅は、時刻が端に届かなければちょうど 530 ミリ秒の後で、どの時刻でも戻らない。
#[kani::proof]
#[kani::unwind(1)]
fn user_caret_blinks_later() {
    let now: u64 = kani::any();
    let next = super::caret::after(kome::Instant::from_nanos(now)).nanos();
    assert!(next >= now);
    assert_eq!(next, if now > u64::MAX - 530_000_000 { u64::MAX } else { now + 530_000_000 });
}

/// 配られたメッセージは、番号と wParam と lParam の全てが点滅のものだけが点滅。
#[kani::proof]
#[kani::unwind(1)]
fn user_caret_blink_message() {
    let [message, wparam, lparam]: [u32; 3] = kani::any();
    assert_eq!(super::caret::blinks(message, wparam, lparam), (message, wparam, lparam) == (0x0118, 0xFFFF, 0x8000_0118));
}

/// user32 が描くのに使う色の番号は、GetSysColor の表の中にあり、[`rgb`](crate::syscolor::rgb) は表のその色。
#[kani::proof]
#[kani::unwind(1)]
fn user_colors_are_in_the_table() {
    use crate::syscolor::{Color, SYSTEM_COLORS, rgb};
    let all = [Color::Window, Color::WindowFrame, Color::WindowText, Color::Face3d, Color::Shadow3d, Color::GrayText, Color::ButtonText, Color::Hilight3d, Color::DarkShadow3d, Color::Light3d, Color::Highlight, Color::HighlightText];
    let at: usize = kani::any();
    kani::assume(at < all.len());
    let index = usize::from(all[at].index());
    assert!(index < SYSTEM_COLORS.len());
    let color = rgb(all[at]);
    assert_eq!(u32::from_le_bytes([color.red, color.green, color.blue, 0]), SYSTEM_COLORS[index] & 0x00FF_FFFF);
}
