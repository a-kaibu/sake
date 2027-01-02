//! 装置の部品の番号の試験。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

use crate::dinput::guids::Instance;
use super::{Enumeration, Filter, Form, Listed, Request, Wanted, enumerate, filter, find, instance, instance_size, matches, objects, record};
use crate::dinput::custom::Kind;

#[test]
fn objects_have_distinct_ids() {
    for (gear, classic, count) in [(Kind::Mouse, false, 8), (Kind::Mouse, true, 8), (Kind::Keyboard, false, 127), (Kind::Keyboard, true, 128)] {
        let all = objects(gear, classic);
        let mut ids: Vec<u32> = all.iter().map(|object| object.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!((all.len(), ids.len()), (count, count));
    }
}

proptest! {
    /// 並ぶ装置はマウスがキーボードより前で、旗の無い全ては二つだけ。
    #[test]
    fn enumeration_lists_mice_first(kind in 0_u32..24, flags: u32, classic: bool) {
        if let Enumeration::Devices(listed) = enumerate(Request { kind, flags: flags & 0x0007_0101 }, classic) {
            prop_assert!(listed.iter().skip_while(|each| each.gear != Kind::Keyboard).all(|each| each.gear == Kind::Keyboard));
            prop_assert!(listed.len() <= 6);
        }
    }

    /// 書く中身は dwSize の長さで、dwSize で始まる。
    #[test]
    fn records_have_their_size(size in 4_u32..0x500, encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)], classic: bool) {
        let listed = Listed { gear: Kind::Mouse, instance: Instance::Emulated };
        let bytes = instance(listed, Form { classic, encoding }, size);
        prop_assert_eq!(bytes.len(), sake_num::host_len(size));
        prop_assert_eq!(bytes.get(..4), Some(&size.to_le_bytes()[..]));
        for object in objects(Kind::Mouse, classic) {
            prop_assert_eq!(record(&object, encoding, size).len(), sake_num::host_len(size));
        }
    }

    /// W の構造体は、名前二つ (260 文字ずつ) が 1 文字に 1 バイト増えた分だけ A の構造体より大きい。
    #[test]
    fn wide_records_hold_wider_names(size in prop_oneof![prop::sample::select(vec![0x230_u32, 0x244, 0x438, 0x44C]), 0x200_u32..0x480, any::<u32>()]) {
        prop_assert_eq!(instance_size(size, Encoding::Ansi), size == 0x230 || size == 0x244);
        prop_assert_eq!(instance_size(size, Encoding::Wide), size.checked_sub(520).is_some_and(|narrow| instance_size(narrow, Encoding::Ansi)));
    }

    /// 種類の欄に当たるオブジェクトだけを選ぶ。
    #[test]
    fn filters_select_by_kind(flags: u32) {
        if let Filter::Kinds(kinds) = filter(flags) {
            for object in objects(Kind::Mouse, false) {
                prop_assert_eq!(matches(&object, kinds), kinds == 0 || object.id & flags & 0x5F != 0);
            }
        }
    }

    /// どのオブジェクトも、その dwType で見つかる。
    #[test]
    fn every_object_is_found_by_its_id(index in any::<prop::sample::Index>(), keyboard: bool, classic: bool) {
        let all = objects(if keyboard { Kind::Keyboard } else { Kind::Mouse }, classic);
        let object = *index.get(&all);
        prop_assert_eq!(find(&all, None, Wanted { object: object.id, how: 2 }), Ok(object));
    }
}
