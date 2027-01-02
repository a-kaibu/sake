//! ソケットの表を、番号ごとに状態を書き下した小さなモデルと比べる。

use super::{Family, Inheritance};
use super::{Close, Held, Kind, Lookup, Sockets};
use proptest::prelude::*;

/// 一つの番号について、ハンドルの表が指す物と、残っている覚え。
#[derive(Clone, Copy, Debug)]
struct Slot {
    /// ハンドルの指す物。
    object: Held<u32>,
    /// この番号で作って、まだ閉じていないソケット。
    remembered: Option<u32>,
}

/// 乱数で選ぶ呼び出し。
#[derive(Clone, Copy, Debug)]
enum Call {
    /// socket。
    Socket(usize),
    /// CloseHandle。
    CloseHandle(usize),
    /// ソケットでない物を作る。
    Other(usize),
    /// closesocket。下位のビットを立てた番号は、同じ物を指すが覚えが無い。
    Close(usize, bool),
    /// 最後の WSACleanup。
    Forget,
}

/// 番号の数。
const HANDLES: usize = 3;

fn call() -> impl Strategy<Value = Call> {
    let at = 0..HANDLES;
    prop_oneof![
        at.clone().prop_map(Call::Socket),
        at.clone().prop_map(Call::CloseHandle),
        at.clone().prop_map(Call::Other),
        (at, any::<bool>()).prop_map(|(at, alias)| Call::Close(at, alias)),
        Just(Call::Forget),
    ]
}

/// `key` の覚えがどれかの番号に残っているか。
fn remembers(slots: &[Slot], key: u32) -> bool {
    slots.iter().any(|slot| slot.remembered == Some(key))
}

proptest! {
    /// どの呼び出しの列でも、引く答えと閉じる答えがモデルと同じで、通し番号は使い回さない。
    #[test]
    fn the_table_matches_the_model(calls in prop::collection::vec(call(), 0..40)) {
        let mut table: Sockets<(usize, bool), u32> = Sockets::default();
        let mut slots = [Slot { object: Held::Nothing, remembered: None }; HANDLES];
        let mut made = 0;
        for call in calls {
            match call {
                Call::Socket(at) => {
                    // ハンドルの表は空いた番号だけを返す。覚えの残る番号なら、前の覚えは消える。
                    let Some(slot) = slots.get_mut(at).filter(|slot| slot.object == Held::Nothing) else { continue };
                    let serial = table.serial();
                    prop_assert_eq!(serial, Some(made));
                    table.add(made, (at, false), (Kind::Datagram, Family::Inet, Inheritance::Inherited));
                    *slot = Slot { object: Held::Socket(made), remembered: Some(made) };
                    made = made.saturating_add(1);
                }
                Call::CloseHandle(at) => {
                    if let Some(slot) = slots.get_mut(at) {
                        slot.object = Held::Nothing;
                    }
                }
                Call::Other(at) => {
                    if let Some(slot) = slots.get_mut(at).filter(|slot| slot.object == Held::Nothing) {
                        slot.object = Held::Other;
                    }
                }
                Call::Close(at, alias) => {
                    let Some(slot) = slots.get(at).copied() else { continue };
                    let remembered = if alias { None } else { slot.remembered };
                    let (lookup, close) = match (remembered, slot.object) {
                        (Some(key), Held::Socket(live)) if key == live => (Lookup::Open(key), Close::Closed { remove_handle: true }),
                        (Some(key), Held::Nothing) => (Lookup::Closed(key), Close::Closed { remove_handle: false }),
                        (Some(_), _) => (Lookup::Reused, Close::Reused),
                        (None, Held::Socket(live)) if remembers(&slots, live) => (Lookup::Alias, Close::Closed { remove_handle: true }),
                        (None, _) => (Lookup::Unknown, Close::NotSocket),
                    };
                    prop_assert_eq!(table.lookup((at, alias), slot.object), lookup);
                    prop_assert_eq!(table.close((at, alias), slot.object), close);
                    if let Some(slot) = slots.get_mut(at) {
                        if matches!(close, Close::Closed { remove_handle: true }) {
                            slot.object = Held::Nothing;
                        }
                        if matches!(lookup, Lookup::Open(_) | Lookup::Closed(_)) {
                            slot.remembered = None;
                        }
                    }
                }
                Call::Forget => {
                    table.forget();
                    for slot in &mut slots {
                        slot.remembered = None;
                    }
                }
            }
        }
    }
}
