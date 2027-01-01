//! 性質の読み書きの決まりの試験。

use super::Api;
use proptest::prelude::*;

use super::{Answer, Change, Header, get, set};
use crate::dinput::custom::Kind;
use crate::dinput::layout::Layout;
use crate::dinput::queue::Shape;

proptest! {
    /// 装置の緩衝の大きさと答えるのは、DIPH_DEVICE の正しい大きさの引数だけ。
    #[test]
    fn only_the_device_passes(size in 0_u32..32, header_size in 0_u32..32, object in any::<u32>(), how in 0_u32..6, keyboard: bool) {
        let gear = if keyboard { Kind::Keyboard } else { Kind::Mouse };
        let layout = if keyboard { Layout::Keyboard } else { Layout::Mouse };
        let answer = get(Api::Eight, gear, Some(Shape::new(layout, None)), 1, Header { size, header_size, object, how, pointer: 4 });
        prop_assert_eq!(answer == Answer::Buffer, size == 20 && header_size == 16 && how == 0 && object == 0);
    }

    /// 読むだけのプロパティは、大きさの合う装置の引数なら書けない。
    #[test]
    fn read_only_properties_are_never_written(id in prop::sample::select(vec![3_u32, 8, 12, 16, 24, 25, 26]), keyboard: bool) {
        let gear = if keyboard { Kind::Keyboard } else { Kind::Mouse };
        let size = super::size_of(id, 4).unwrap();
        prop_assert_eq!(set(Api::Eight, gear, None, id, Header { size, header_size: 16, object: 0, how: 0, pointer: 4 }), Change::Fail(super::DIERR_READONLY));
    }

    /// dinput.dll の装置は、dinput8 で足されたプロパティを指せず、他の測った番号は dinput8.dll と同じ。
    #[test]
    fn classic_devices_lack_the_newer_properties(id in prop_oneof![Just(1u32), Just(2), Just(3), Just(4), Just(7), Just(20), Just(22), Just(23)], object in 0..16u32) {
        let shape = Some(Shape::new(Layout::Mouse, None));
        let header = Header { size: match id { 4 => 24, 20 => 536, _ => 20 }, header_size: 16, object, how: 1, pointer: 4 };
        let classic = get(Api::Classic, Kind::Mouse, shape, id, header);
        let eight = get(Api::Eight, Kind::Mouse, shape, id, header);
        if matches!(id, 20 | 22 | 23) && !matches!(eight, Answer::Fail(super::DIERR_OBJECTNOTFOUND)) {
            prop_assert_eq!(classic, Answer::Fail(super::DIERR_UNSUPPORTED));
        } else if !matches!(id, 20 | 22 | 23) {
            prop_assert_eq!(classic, eight);
        }
    }
}
