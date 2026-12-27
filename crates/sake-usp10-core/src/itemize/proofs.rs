//! 区切りの部屋の数の証明。

use super::{Pieces, Room, room_for};

/// 区切りの数が文字の数を越えなければ、足りると答えた部屋には区切りの全てと終わりの一つが入り、部屋を増やして足りなくなることは無いこと。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_item_room() {
    let (items, chars, room): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(items <= chars);
    let found = room_for(Pieces { items, chars }, room);
    assert_eq!(found == Room::Short, room <= items);
    assert_eq!(found == Room::Enough, room > chars);
    if found == Room::Enough {
        assert!(room - items >= 1);
        assert!(room == u32::MAX || room_for(Pieces { items, chars }, room + 1) == Room::Enough);
    }
}
