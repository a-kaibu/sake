use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{Coord, Extent, GlEnum, GlInt};

use super::{get_tex_image, tex_image_1d, tex_image_2d, tex_sub_image_1d, tex_sub_image_2d};
use crate::view::testing::Host;

const TEXTURE_1D: u32 = 0x0de0;
const TEXTURE_2D: u32 = 0x0de1;
const RGBA: u32 = 0x1908;
const UNSIGNED_BYTE: u32 = 0x1401;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 置いた画像を読み出すと、置いた色が戻り、一部を替えるとその画素だけが変わる。
    #[test]
    fn an_image_comes_back(texels in proptest::array::uniform16(any::<u8>()), patch in any::<[u8; 4]>(), x in 0_i32..2, y in 0_i32..2) {
        let mut host = Host::new();
        host.place(Va::new(0x100), &texels);
        host.place(Va::new(0x180), &patch);
        let (plane, rgba, byte) = (GlEnum(TEXTURE_2D), GlEnum(RGBA), GlEnum(UNSIGNED_BYTE));
        tex_image_2d(host.view(), (plane, GlInt(0), GlEnum(0x8058), Extent(2), Extent(2), GlInt(0), rgba, byte, Va::new(0x100))).unwrap();
        tex_sub_image_2d(host.view(), (plane, GlInt(0), Coord(x), Coord(y), Extent(1), Extent(1), rgba, byte, Va::new(0x180))).unwrap();
        get_tex_image(host.view(), (plane, GlInt(0), rgba, byte, Va::new(0x200))).unwrap();
        let mut expected = texels;
        let at = usize::try_from(y.checked_mul(8).unwrap().checked_add(x.checked_mul(4).unwrap()).unwrap()).unwrap();
        for (to, from) in expected.iter_mut().skip(at).zip(patch) {
            *to = from;
        }
        prop_assert_eq!(host.bytes(Va::new(0x200), 16), expected.to_vec());
    }

    /// 一次元の画像も同じ。
    #[test]
    fn a_line_comes_back(texels in any::<[u8; 8]>(), patch in any::<[u8; 4]>()) {
        let mut host = Host::new();
        host.place(Va::new(0x100), &texels);
        host.place(Va::new(0x180), &patch);
        let (target, rgba, byte) = (GlEnum(TEXTURE_1D), GlEnum(RGBA), GlEnum(UNSIGNED_BYTE));
        tex_image_1d(host.view(), (target, GlInt(0), GlEnum(0x8058), Extent(2), GlInt(0), rgba, byte, Va::new(0x100))).unwrap();
        tex_sub_image_1d(host.view(), (target, GlInt(0), Coord(1), Extent(1), rgba, byte, Va::new(0x180))).unwrap();
        get_tex_image(host.view(), (target, GlInt(0), rgba, byte, Va::new(0x200))).unwrap();
        prop_assert_eq!(host.bytes(Va::new(0x200), 4), texels.iter().copied().take(4).collect::<Vec<_>>());
        prop_assert_eq!(host.bytes(Va::new(0x204), 4), patch.to_vec());
    }
}
