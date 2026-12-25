//! RichEdit の状態の答えの Kani の検証。

use super::{Change, Edition, RichText, Seen, answer, modified_after};

fn edition() -> Edition {
    if kani::any() { Edition::One } else { Edition::Two }
}

fn seen() -> Seen {
    match kani::any::<u8>() % 3 {
        0 => Seen::Plain,
        1 => Seen::First,
        _ => Seen::Later,
    }
}

fn state() -> RichText {
    RichText { edition: edition(), limit: kani::any(), modified: kani::any(), events: kani::any(), font: kani::any(), links: kani::any(), seen: seen() }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_rich_state_answers() {
    let rich = state();
    let (message, wparam, lparam): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let Some((after, value)) = answer(rich, message, wparam, lparam) else { return };
    let limit = match message { 0x00C5 => 0x1_0000, 0x0435 => lparam, _ => rich.limit };
    let events = if message == 0x0445 { 0x0400_0000 } else { rich.events };
    assert_eq!(after, RichText { limit, events, links: rich.links || message == 0x045B, modified: if message == 0x00B9 { 0 } else { rich.modified }, ..rich });
    assert!(rich.edition == Edition::Two || !matches!(message, 0x043B | 0x0445 | 0x045B | 0x0128 | 0x0087 | 0x0101));
    assert_eq!(value, match message {
        0x00D5 => rich.limit,
        0x00B8 => rich.modified,
        0x0443 => 0x00FF_FFFF,
        0x043B => rich.events,
        0x0087 => 0x008F,
        0x007D if wparam == 0xFFFF_FFF0 => 1,
        _ => 0,
    });
}

#[kani::proof]
#[kani::unwind(3)]
fn user_rich_modified() {
    let (edition, before): (Edition, u32) = (edition(), kani::any());
    assert_eq!(modified_after(edition, Change::Read { japanese: kani::any() }, before), Some(u32::MAX));
    for change in [Change::Set, Change::Refused] {
        let after = modified_after(edition, change, before);
        assert!(match after {
            None => edition == Edition::Two && change == Change::Set && before != 0,
            Some(after) => after == if edition == Edition::One { u32::MAX } else { before },
        });
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_rich_seen() {
    let (before, first, second): (Seen, bool, bool) = (seen(), kani::any(), kani::any());
    let once = before.after(first);
    let twice = once.after(second);
    assert_eq!(once == Seen::Plain, before == Seen::Plain && !first);
    assert_eq!(once == Seen::First, before == Seen::Plain && first);
    let rich = RichText { seen: twice, ..state() };
    assert_eq!(rich.kept(), before != Seen::Plain || first);
}
