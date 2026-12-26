use super::{SET_SIZE, State, returned, words};

/// どの頼みと様子でも、頼んでいない読み書きは知らせず、`POLLHUP` は向きが終わったときだけで、書けるとは知らせない。
#[kani::proof]
fn only_asked_events_come_back() {
    let events: u16 = kani::any();
    let state = State { readable: kani::any(), writable: kani::any(), read_ended: kani::any(), write_ended: kani::any() };
    let got = returned(events, state);
    assert_eq!(got & !(events | 0x10), 0);
    assert!(got & 0x10 == 0 || state.read_ended || state.write_ended);
    assert!(got & 0x10 == 0 || got & 0x0104 == 0);
}

/// どの数でも、語は記述子を全て入れられて一つも余らない。
#[kani::proof]
fn words_fit_the_count() {
    let count: u32 = kani::any();
    match words(count) {
        Some(length) => {
            assert!(count <= SET_SIZE && length * 32 >= count);
            assert!(length == 0 || (length - 1) * 32 < count);
        }
        None => assert!(count > SET_SIZE),
    }
}
