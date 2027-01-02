//! 属性の問い合わせを、書く所をゲストのメモリにして呼ぶ性質。

use proptest::prelude::*;

use super::*;
use crate::view::testing::Host;

/// 答えを書く所。
const AT: Va = Va::new(0x100);
/// 何も書かなかったと分かる値。
const UNTOUCHED: u32 = 0x7777_7777;

/// 名前を知っている値の問い合わせ。
const NAMES: [u32; 7] = [0x8622, 0x8623, 0x8624, 0x8625, 0x886a, 0x889f, 0x8626];

proptest! {
    /// 番号を名前より先に確かめ、断るときは 0 を書く。番号 0 の今の値は何も書かない。
    #[test]
    fn queries_refuse_the_number_before_the_name(index in 0u32..32, name in prop_oneof![proptest::sample::select(NAMES.to_vec()), 0x8620u32..0x8890]) {
        let mut host = Host::new();
        host.place(AT, &UNTOUCHED.to_le_bytes());
        get_vertex_attrib::<i32>(host.view(), (GlEnum(index), GlEnum(name), AT)).unwrap();
        let error = if index >= 16 {
            Some(GlError::InvalidValue)
        } else if !NAMES.contains(&name) {
            Some(GlError::InvalidEnum)
        } else if name == 0x8626 && index == 0 {
            Some(GlError::InvalidOperation)
        } else {
            None
        };
        prop_assert_eq!(host.context.ask_error(), error);
        let wrote = host.word(AT);
        match error {
            Some(GlError::InvalidValue | GlError::InvalidEnum) => prop_assert_eq!(wrote, 0),
            Some(_) => prop_assert_eq!(wrote, UNTOUCHED),
            None => prop_assert_ne!(wrote, UNTOUCHED),
        }
    }

    /// 配列の番地は、番号と名前が合うときだけ書く。
    #[test]
    fn places_are_written_only_when_asked_right(index in 0u32..32, name in prop_oneof![Just(POINTER), 0x8640u32..0x8650]) {
        let mut host = Host::new();
        host.place(AT, &UNTOUCHED.to_le_bytes());
        get_vertex_attrib_pointer(host.view(), (GlEnum(index), GlEnum(name), WordOut::narrow(AT))).unwrap();
        let fine = index < 16 && name == POINTER;
        prop_assert_eq!(host.word(AT), if fine { 0 } else { UNTOUCHED });
        prop_assert_eq!(host.context.ask_error().is_none(), fine);
    }
}
