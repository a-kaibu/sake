//! UI の状態の語の Kani の検証。

use sake_user32_core::marks::Cues;

use super::{Change, HIDE_ALL, SHOW_ALL, UIS_INITIALIZE, changes, word};

#[kani::proof]
#[kani::unwind(1)]
fn user_ui_state_word() {
    let (focus, accel): (bool, bool) = (kani::any(), kani::any());
    assert_eq!(word(Cues { focus, accel }), u32::from(focus) + u32::from(accel) * 2);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_ui_state_change() {
    let (wparam, focus, accel, keyboard): (u32, bool, bool, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    let cues = Cues { focus, accel };
    let after = match wparam {
        3 => Some(Cues::both(!keyboard)),
        0x0003_0001 => Some(Cues::both(true)),
        0x0003_0002 => Some(Cues::both(false)),
        0x0001_0002 => Some(Cues { focus: false, accel }),
        _ => None,
    };
    let sent = |after: Cues| match wparam {
        3 if after.focus => HIDE_ALL,
        3 => SHOW_ALL,
        other => other,
    };
    assert_eq!((UIS_INITIALIZE, HIDE_ALL, SHOW_ALL), (3, 0x0003_0001, 0x0003_0002));
    assert_eq!(changes(wparam, cues, keyboard), after.map(|after| if after == cues { Change::Same } else { Change::To(sent(after)) }));
}
