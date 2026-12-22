//! ハッシュの項目の受け取り先と、開いていないハンドルの答え。

use super::{Bad, Room, room_for};

/// 受け取り先が NULL なら大きさだけを答え、入るときだけ書く。開いていないハンドルは 0 だけが無効な引数。任意の値。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_crypt_param_answers() {
    let (data, room, need): (u32, u32, u32) = kani::any();
    let expected = match (data, room >= need) {
        (0, _) => Room::Ask,
        (_, true) => Room::Write,
        (_, false) => Room::Short,
    };
    assert!(room_for(data, room, need) == expected);
    assert!((Bad::of(data) == Bad::Null) == (data == 0));
}
