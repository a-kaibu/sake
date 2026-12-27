//! LoadStringW 後の観測を GetSystemMetrics に限る遷移と、ダイアログとその子の一度だけの準備。

use super::super::{Borders, FrameEra, SM_CXFRAME, SM_CXPADDEDBORDER};
use super::{History, MetricsOnce, Once, Role, SM_CXSIZE, CAPTION_INDEX, metric_preparation};
use super::dialog::Prepares;
use crate::frame::bars::without_bars;
use crate::Rect;
use sake::pe::SubsystemVersion;

fn history(number: u8) -> History {
    match number % 5 {
        0 => History::Pending,
        1 => History::SharedPending,
        2 => History::WidePending,
        3 => History::Done,
        _ => History::Unknown,
    }
}

/// 範囲: 二つの準備それぞれの全5状態。LoadStringW の観測の合成、不明の保持、共有APIへの投影と GetSystemMetrics の番号別の範囲。Windows 自体の振る舞いは縦断試験。
#[kani::proof]
#[kani::unwind(1)]
fn user_metric_wide_history_scope() {
    let initial = MetricsOnce { called: history(kani::any()), sized: history(kani::any()), dialog: kani::any() };
    let after = MetricsOnce { called: initial.called.after_wide(), sized: initial.sized.after_wide(), dialog: initial.dialog };
    assert_eq!(after.called.after_wide(), after.called);
    assert_eq!(after.sized.after_wide(), after.sized);
    assert_eq!(after.called() == Once::Done, initial.called() == Once::Done);
    assert_eq!(after.sized() == Once::Done, initial.sized() == Once::Done);
    assert_ne!(after.called(), Once::Pending);
    assert_ne!(after.sized(), Once::Pending);
    if matches!(initial.called, History::SharedPending | History::Unknown) {
        assert_eq!(after.called, History::Unknown);
        assert!(metric_preparation(after, CAPTION_INDEX, Role::Clean).is_err());
    }
    if matches!(initial.sized, History::SharedPending | History::Unknown) {
        assert_eq!(after.sized, History::Unknown);
        assert!(metric_preparation(after, SM_CXSIZE, Role::Trigger).is_err());
    }
    assert_eq!(History::Pending.after_shared_prefix().after_wide(), History::Unknown);
    assert_eq!(History::Pending.after_wide().after_shared_prefix(), History::Unknown);
    if initial.called == History::Pending {
        assert_eq!(metric_preparation(after, CAPTION_INDEX, Role::Clean), Ok((true, false)));
        assert!(metric_preparation(after, 0, Role::Clean).is_err());
    }
    if initial.sized == History::Pending && initial.called == History::Done {
        assert_eq!(metric_preparation(after, SM_CXSIZE, Role::Trigger), Ok((false, true)));
        let other: i32 = kani::any();
        kani::assume(other != SM_CXSIZE);
        assert!(metric_preparation(after, other, Role::Trigger).is_err());
    }
}

/// 子の準備は済ませるものだけを済みにし、他の準備を変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_metrics_control_created() {
    let initial = MetricsOnce { called: history(kani::any()), sized: history(kani::any()), dialog: kani::any() };
    let (prepares, sized, dialog) = match kani::any::<u8>() % 3 {
        0 => (Prepares::Nothing, false, false),
        1 => (Prepares::Size, true, false),
        _ => (Prepares::SizeAndDialog, true, true),
    };
    let mut after = initial;
    after.control_created(prepares);
    assert_eq!(after.called, initial.called);
    assert_eq!(after.sized, if sized { History::Done } else { initial.sized });
    assert_eq!(after.dialog, initial.dialog || dialog);
}

/// 最初のダイアログの準備は一度だけで、GetSystemMetrics の準備を変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_metrics_first_dialog() {
    let initial = MetricsOnce { called: history(kani::any()), sized: history(kani::any()), dialog: kani::any() };
    let rich: bool = kani::any();
    let mut after = initial;
    assert_eq!(after.first_dialog(rich), !initial.dialog && !rich);
    assert_eq!(after, MetricsOnce { dialog: true, ..initial });
    assert!(!after.first_dialog(kani::any()));
}

/// 画面の大きさは 640x480 以上で、画面に付いて動く番号は大きさの差だけ動き、他の番号は測った値のまま。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_screen_metrics_follow_the_screen() {
    use sake::run::Screen;
    let index: i32 = kani::any();
    let value: i32 = kani::any();
    kani::assume((-4096..=4096).contains(&value));
    let screen: Screen = kani::any();
    let (width, height) = screen.size();
    assert!(width >= 640 && height >= 480);
    let moved = super::on_screen(screen, index, value).wrapping_sub(value);
    let expected = match index {
        0 | 16 | 59 | 61 | 78 => width - 1024,
        1 | 17 | 60 | 62 | 79 => height - 768,
        _ => 0,
    };
    assert_eq!(moved, expected);
}

/// 手続きが小さい範囲を答えても、動かす大きさは SM_CXMINTRACK・SM_CYMINTRACK より小さくならず、それ以上なら変わらない。左上は同じ。
/// 任意の長方形。
#[kani::proof]
#[kani::unwind(1)]
fn user_tracked_floor() {
    let (left, top, right, bottom): (i32, i32, i32, i32) = kani::any();
    let rect = crate::Rect { left, top, right, bottom };
    let got = crate::frame::screen::floored(rect);
    assert_eq!((got.left, got.top), (left, top));
    let (least_right, least_bottom) = (left.saturating_add(crate::frame::MIN_TRACK.0), top.saturating_add(crate::frame::MIN_TRACK.1));
    assert_eq!(got.right, if right < least_right { least_right } else { right });
    assert_eq!(got.bottom, if bottom < least_bottom { least_bottom } else { bottom });
}

/// スクロールバーを除いたクライアントは、任意の様式と長方形で、左上を変えず、WS_VSCROLL (0x200000) と WS_HSCROLL (0x100000) の
/// ある側だけを 17 縮め、縮めた後も幅と高さが残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_frame_without_bars() {
    let client = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let style: u32 = kani::any();
    let (vertical, horizontal) = (style & 0x0020_0000 != 0, style & 0x0010_0000 != 0);
    let wide = i64::from(client.right) - 17 > i64::from(client.left) && client.right.checked_sub(17).is_some();
    let tall = i64::from(client.bottom) - 17 > i64::from(client.top) && client.bottom.checked_sub(17).is_some();
    let fits = (!vertical || wide) && (!horizontal || tall);
    match without_bars(client, style) {
        Some(inner) => {
            assert!(fits && (inner.left, inner.top) == (client.left, client.top));
            assert!(client.right.checked_sub(inner.right) == Some(if vertical { 17 } else { 0 }));
            assert!(client.bottom.checked_sub(inner.bottom) == Some(if horizontal { 17 } else { 0 }));
        }
        None => assert!(!fits),
    }
}

/// 枠の太さは、上の番号だけで決まる: 4 と 5 は細く、6 からは太い枠と同じ。4 より古い版は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn user_frame_era_versions() {
    let version = SubsystemVersion { major: kani::any(), minor: kani::any() };
    match FrameEra::of(version) {
        Ok(FrameEra::Thin) => assert!(version.major == 4 || version.major == 5),
        Ok(FrameEra::Padded) => assert!(version.major >= 6),
        Err(_) => assert!(version.major < 4),
    }
    assert!(FrameEra::Thin.captioned() < FrameEra::Padded.captioned());
    assert_eq!(FrameEra::Padded.captioned(), FrameEra::sizing());
}

/// 決まり方が替えるのは枠の三つの番号だけで、SM_CXFRAME と SM_CXPADDEDBORDER の和は変わらない。
#[kani::proof]
#[kani::unwind(3)]
fn user_frame_era_metrics() {
    let (index, value): (i32, i32) = (kani::any(), kani::any());
    assert_eq!(FrameEra::Padded.metric(index, value), value);
    if !matches!(index, 32 | 33 | 92) {
        assert_eq!(FrameEra::Thin.metric(index, value), value);
    }
    let (frame, padded) = (SM_CXFRAME, SM_CXPADDEDBORDER);
    for index in [32, 33] {
        assert_eq!(FrameEra::Thin.metric(index, frame) + FrameEra::Thin.metric(92, padded), frame + padded);
    }
    let words = [kani::any::<u32>(), kani::any::<u32>()];
    let Borders { border, padded: rest } = FrameEra::Thin.nonclient(Borders { border: words[0], padded: words[1] });
    assert_eq!((border, rest), (words[0].saturating_add(words[1]), 0));
    let Borders { border, padded: rest } = FrameEra::Padded.nonclient(Borders { border: words[0], padded: words[1] });
    assert_eq!((border, rest), (words[0], words[1]));
}

/// フォーカスを当てると最初のダイアログの準備だけが済む。
#[kani::proof]
#[kani::unwind(1)]
fn user_metrics_focused() {
    let initial = MetricsOnce { called: history(kani::any()), sized: history(kani::any()), dialog: kani::any() };
    let mut after = initial;
    after.focused();
    assert_eq!(after, MetricsOnce { dialog: true, ..initial });
    assert!(!after.first_dialog(kani::any()));
}

/// 題名の欄のある様式: WS_BORDER と WS_DLGFRAME が共に立つ。
#[kani::proof]
#[kani::unwind(1)]
fn user_captioned_style() {
    let style: u32 = kani::any();
    assert_eq!(crate::frame::captioned(style), style & 0x0080_0000 != 0 && style & 0x0040_0000 != 0);
}
