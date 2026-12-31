use proptest::prelude::*;
use sake_mem::guest::Va;

use crate::image::Image;
use crate::order::{NewLevel, Order};
use crate::texture::Target;
use crate::texture::level::Looks;
use crate::texture::upload::{Size, Whole};
use crate::view::testing::Host;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 画像を受け取らない呼び出しは何もせず、どの大きさでも番号の面でなければ色の画像を作れる。
    #[test]
    fn other_calls_do_nothing(base in any::<u32>(), width in 0_u32..8, height in 0_u32..8) {
        let mut host = Host::new();
        let before = host.context.groups.list_base;
        let (context, shared) = host.view().current.unwrap();
        context.apply_image(shared, &Order::ListBase(base)).unwrap();
        prop_assert_eq!(context.groups.list_base, before);
        let made = context.colored(Some(&Image::NONE), sake_geom::Size { width, height });
        prop_assert!(made.is_ok());
    }

    /// 面の行は、新しい画像の色になる。
    #[test]
    fn rows_become_an_image(color in any::<[u8; 4]>()) {
        let mut host = Host::new();
        let new = NewLevel { target: Target::Plane, word: 0x0de1, level: 0, internal: 0x8058, size: Size { width: 1, height: 1, border: 0 } };
        let (context, shared) = host.view().current.unwrap();
        let whole: Whole = Whole::copied(new.target, crate::texture::upload::Spot { word: new.word, level: new.level }, new.internal, new.size, crate::texture::upload::Sides::Powers).unwrap();
        let looks: Looks = whole.looks;
        context.copy_into(shared, new.target, &whole, &[vec![color.map(|part| f32::from(part) / 255.0)]]);
        prop_assert_eq!(looks.width, 1);
        context.apply_image(shared, &Order::LoadTexture(new, [0x1908, 0x1401], None)).unwrap();
        crate::texture::images::get_tex_image(host.view(), (sake_winapi::args::GlEnum(0x0de1), sake_winapi::args::GlInt(0), sake_winapi::args::GlEnum(0x1908), sake_winapi::args::GlEnum(0x1401), Va::new(0x200))).unwrap();
        prop_assert_eq!(host.bytes(Va::new(0x200), 4), vec![0; 4]);
    }
}
