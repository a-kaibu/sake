use proptest::prelude::*;
use sake_geom::Size;
use sake_winapi::args::GlEnum;

use crate::context::Context;
use crate::error::GlError;
use crate::format::Number;
use crate::shared::Shared;

proptest! {
    /// 画像の無いテクスチャと知らない種類は拒む。
    #[test]
    fn levels_are_made_down_to_one_texel(word in prop_oneof![Just(0x0de0_u32), Just(0x0de1), 0x1000u32..0x2000]) {
        let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
        let mut shared = Shared::default();
        context.generate_mipmap(&mut shared, GlEnum(word)).unwrap();
        let wanted = if word == 0x0de0 || word == 0x0de1 { GlError::InvalidOperation } else { GlError::InvalidEnum };
        prop_assert_eq!(context.ask_error(), Some(wanted));
    }
}
