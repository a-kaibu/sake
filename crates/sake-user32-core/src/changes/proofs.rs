//! 新しい入力の印の、任意の範囲と順についての性質。

use kome::Instant;

use super::{Changes, QS_ALLPOSTMESSAGE, QS_KEY, QS_MOUSEBUTTON, QS_MOUSEMOVE, QS_PAINT, QS_POSTMESSAGE, QS_SENDMESSAGE, QS_TIMER, MessageRange, covered};

/// 任意の範囲と任意の番号: 前向きの範囲が選ぶ番号の種類は必ず降り、投函の印はいつも降りる。前向きの範囲がどのキーの番号も選ばなければ、
/// キーの印は残る (WM_QUEUESYNC だけの範囲を除く)。
#[kani::proof]
#[kani::unwind(1)]
fn user_changes_covered() {
    let (first, last, number): (u32, u32, u32) = kani::any();
    let bits = covered(Some(MessageRange { first, last }));
    assert_eq!(covered(None), u32::MAX);
    assert_eq!(bits & (QS_POSTMESSAGE | QS_SENDMESSAGE), QS_POSTMESSAGE | QS_SENDMESSAGE);
    assert_eq!(bits & QS_ALLPOSTMESSAGE != 0, first == 0 && last == u32::MAX);
    let top = if last == 0 { u32::MAX } else { last };
    let forward = first <= top;
    let chosen = forward && first <= number && number <= top;
    let kind = match number {
        0x0100..=0x0109 => QS_KEY,
        0x00A0 | 0x0200 => QS_MOUSEMOVE,
        0x00A1..=0x00A9 | 0x0201..=0x020E => QS_MOUSEBUTTON,
        0x0113 | 0x0118 => QS_TIMER,
        0x000F => QS_PAINT,
        _ => 0,
    };
    assert!(!chosen || bits & kind == kind);
    if forward && (first, last) != (0x23, 0x23) {
        assert_eq!(bits & QS_KEY != 0, first <= 0x109 && top >= 0x100);
        assert_eq!(bits & QS_MOUSEBUTTON != 0, first <= 0x20E && top >= 0xA1 && !(first > 0xA9 && top < 0x201));
    }
    if !forward {
        assert_eq!(bits & QS_KEY != 0, first > 0x100 && last < 0x109);
    }
}

/// 新しい入力の印: 任意の印を二つ重ね、任意の範囲の取り出しを二度する。及ぶ種類だけが降り、装置から届いたマウスの動きは初めの及ぶ取り出しの
/// 後も残って二度目で降りる。尋ねた種類は降り、他は残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_changes_follow_the_peeks() {
    let mut changes = Changes::default();
    assert_eq!(changes.pending(u32::MAX), 0);
    let [first, second, mask]: [u32; 3] = kani::any();
    changes.mark(first);
    changes.mark(second);
    let marked = first | second;
    assert_eq!(changes.pending(mask), marked & mask);
    let now = Instant::from_nanos(kani::any());
    let range: Option<(u32, u32)> = kani::any();
    let range = range.map(MessageRange::from);
    let gone = covered(range);
    changes.checked(range, now);
    let moved = marked & gone & QS_MOUSEMOVE;
    assert_eq!(changes.pending(u32::MAX), marked & !gone | moved);
    changes.checked(range, now);
    assert_eq!(changes.pending(u32::MAX), marked & !gone);
    changes.asked(mask, now);
    assert_eq!(changes.pending(u32::MAX), marked & !gone & !mask);
}

/// タイマの印: 降ろしていなければ立ち、降ろした時刻より後に出せるようになったものだけが立つ。タイマに及ばない尋ね方では変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn user_timer_is_new_after_the_check() {
    let mut changes = Changes::default();
    let (at, fired) = (Instant::from_nanos(kani::any()), Instant::from_nanos(kani::any()));
    let mask: u32 = kani::any();
    assert!(changes.timer(fired));
    changes.asked(mask, at);
    assert_eq!(changes.timer(fired), mask & QS_TIMER == 0 || fired > at);
}

/// 任意の印: GetInputState の尋ね方はキーとボタンの印だけを降ろし、他の印とタイマの印は残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_input_state_lowers_two_marks() {
    let bits: u32 = kani::any();
    let (now, fired) = (Instant::from_nanos(kani::any()), Instant::from_nanos(kani::any()));
    let mut changes = Changes::default();
    changes.mark(bits);
    changes.asked(QS_KEY | QS_MOUSEBUTTON, now);
    assert_eq!(changes.pending(u32::MAX), bits & !0x5);
    assert!(changes.timer(fired));
}
