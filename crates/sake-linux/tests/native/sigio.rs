//! `O_ASYNC` の知らせの場面 (guest/linux/sigio.c) を、本物と sake で比べる。

use sake_testkit::linux;

use super::{agrees_across_turns, place};

/// 場面の名前。
pub(super) const SCENES: [&str; 6] = ["pipes", "owners", "local", "internet", "sockets", "full"];

#[test]
fn asynchronous_signals_match_linux() {
    let guest = place(linux::ASYNC_SIGNALS).unwrap();
    for scene in SCENES {
        guest.compare(&[scene], &[]).unwrap();
    }
}

/// 順番をどこで替えても、同じ答えになる。
#[test]
fn asynchronous_signals_do_not_depend_on_where_the_turns_change() {
    let guest = place(linux::ASYNC_SIGNALS).unwrap();
    for scene in SCENES {
        agrees_across_turns(&guest, &[scene], &[]).unwrap();
    }
}
