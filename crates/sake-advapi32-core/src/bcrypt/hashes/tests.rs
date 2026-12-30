use proptest::prelude::*;
use sake_winapi::args::{Capacity, FromArg, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;

use super::{HashHandle, create_hash, destroy_hash, finish_hash, get_property, hash_data};
use crate::bcrypt::SUCCESS;
use crate::bcrypt::fixture::{OUT, World, refused};

/// ハッシュの値の出力先。
const DIGEST: u32 = 0x200;
/// データの番地。
const DATA: u32 = 0x300;
/// 大きさの出力先。
const RESULT: u32 = 0x50;

/// `data` を `pieces` の長さに分けて足した SHA-256。
fn digest(data: &[u8], pieces: u32) -> Vec<u8> {
    let mut world = World::new();
    let provider = world.open("SHA256", 0);
    let args = (provider, HandleOut::from_arg(OUT), Va::new(0), Capacity(0), Va::new(0), Capacity(0), Flags(0));
    assert_eq!(create_hash(world.view(), args).unwrap().value, SUCCESS);
    let hash = HashHandle(world.word(OUT));
    world.put(DATA, data);
    let length = u32::try_from(data.len()).unwrap();
    let step = pieces.max(1);
    let mut at = 0;
    loop {
        let size = step.min(length.saturating_sub(at));
        let added = hash_data(world.view(), (hash, Va::new(DATA.saturating_add(at)), Capacity(size), Flags(0))).unwrap();
        assert_eq!(added.value, SUCCESS);
        at = at.saturating_add(size);
        if at >= length {
            break;
        }
    }
    assert_eq!(finish_hash(world.view(), (hash, Va::new(DIGEST), Capacity(32), Flags(0))).unwrap().value, SUCCESS);
    let value = world.bytes(DIGEST, 32);
    assert_eq!(destroy_hash(world.view(), (hash,)).unwrap().value, SUCCESS);
    assert!(refused(&destroy_hash(world.view(), (hash,))));
    value
}

proptest! {
    /// 分けて足しても、まとめて足しても、同じ値。
    #[test]
    fn pieces_do_not_change_the_digest(data in prop::collection::vec(any::<u8>(), 0..80), pieces in 1_u32..30) {
        prop_assert_eq!(digest(&data, pieces), digest(&data, 1000));
    }

    /// 要る大きさを聞くと 4 が返り、入れ物があって足りれば値を書く。
    #[test]
    fn the_object_length_is_reported(room in 0_u32..8) {
        let mut world = World::new();
        let provider = world.open("SHA1", 0);
        let name = world.name("ObjectLength");
        let status = get_property(world.view(), (provider, name, Va::new(DIGEST), Capacity(room), Va::new(RESULT), Flags(0))).unwrap().value;
        prop_assert_eq!(world.word(RESULT), 4);
        prop_assert_eq!(status == SUCCESS, room >= 4);
        prop_assert_eq!(world.word(DIGEST) != 0, room >= 4);
    }
}
