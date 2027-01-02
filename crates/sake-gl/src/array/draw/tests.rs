use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{Extent, GlEnum, GlInt};
use sake_winapi::portable::ArrayIndex;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::{DrawArrays, DrawElements, DrawRangeElements, array_element};
use crate::error::GlError;
use crate::order::Order;
use crate::order::perform::Makes;
use crate::view::testing::Host;

const fn narrow(value: i32) -> ArrayIndex {
    ArrayIndex { value, width: Word::Narrow }
}

const TRIANGLES: u32 = 4;
const UNSIGNED_BYTE: u32 = 0x1401;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 数だけの要素を持つ呼び出しになり、負の数と知らないつなぎ方は何も描かない。
    #[test]
    fn draws_hold_their_count(primitive in 0u32..12, first in -4i32..4, count in -2i32..6) {
        let mut host = Host::new();
        let made = DrawArrays::make(host.view(), (GlEnum(primitive), narrow(first), Extent(count))).unwrap();
        let error = host.context.ask_error();
        let drawn = made.is_some();
        prop_assert_eq!(drawn, primitive < 10 && count > 0);
        prop_assert_eq!(error, (primitive >= 10).then_some(GlError::InvalidEnum).or((count < 0).then_some(GlError::InvalidValue)));
        array_element(host.view(), (narrow(first),)).unwrap();
    }
}

#[test]
fn listed_elements_check_their_range() {
    let mut host = Host::new();
    host.place(Va::new(0x100), &[0, 1, 2]);
    let at = Va::new(0x100);
    let made = DrawElements::make(host.view(), (GlEnum(TRIANGLES), Extent(3), GlEnum(UNSIGNED_BYTE), at)).unwrap();
    assert_eq!(made, Some(Order::Batch(TRIANGLES, Vec::new())));
    let range = (GlEnum(TRIANGLES), GlInt(0), GlInt(1), Extent(3), GlEnum(UNSIGNED_BYTE), at);
    assert!(DrawRangeElements::make(host.view(), range).is_err());
    let unknown = (GlEnum(TRIANGLES), Extent(3), GlEnum(0), at);
    assert_eq!(DrawElements::make(host.view(), unknown).unwrap(), None);
    assert_eq!(host.context.ask_error(), Some(GlError::InvalidEnum));
}

#[test]
fn a_wide_negative_element_is_refused() {
    let mut host = Host::new();
    let wide = ArrayIndex { value: -2, width: Word::Wide };
    assert!(matches!(array_element(host.view(), (wide,)), Err(Halt::Refused(_))));
    assert!(matches!(DrawArrays::make(host.view(), (GlEnum(TRIANGLES), wide, Extent(3))), Err(Halt::Refused(_))));
}
