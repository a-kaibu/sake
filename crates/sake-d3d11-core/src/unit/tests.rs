//! 形の番号の表どうしの性質。番号は少ないので、名のある番号と表の外の番号を全て当てる。

use crate::unit::Uses;
use super::{Block, Unit, family, serves, typeless, unit};
use crate::formats::{Samples, entry, support};

/// 名のある番号の後まで、全ての形。
fn formats() -> impl Iterator<Item = u32> {
    0..200
}

/// 仲間の番号は仲間の中で一つで、単位は仲間で同じ。型の無い形は、仲間が他にもある形の代表に限る。
#[test]
fn a_family_has_one_typeless_head() {
    for format in formats() {
        let head = family(format);
        assert_eq!((family(head), unit(head)), (head, unit(format)), "{format}");
        let others = formats().filter(|other| family(*other) == format).count();
        assert_eq!(typeless(format), others > 1, "{format}");
    }
}

/// 型の無い形そのものは、塗る先にも標本を取る先にもならない (使い道の旗に無い)。使えるのは仲間の形で見たとき。
#[test]
fn a_typeless_format_serves_what_its_members_serve() {
    /// 標本を取る・塗る先・深さ・順の無い見え方。
    const VIEWS: u32 = 0x300 | 0x4000 | 0x1_0000 | 0x200_0000;
    for format in formats() {
        for bit in (0..32).map(|shift| 1u32 << shift) {
            let members = formats().any(|member| family(member) == format && support(member) & bit != 0);
            assert_eq!(serves(format, Uses(bit)), if typeless(format) { members } else { support(format) & bit != 0 }, "{format} {bit:#x}");
        }
        assert!(!serves(format, Uses(0)), "{format}");
        if typeless(format) {
            assert_eq!(support(format) & VIEWS, 0, "{format}");
        }
    }
}

/// 画素の単位の無い形は、形なし (0)・1 ビットの形 (66)・動画の形 (101 から 114)・名の無い番号だけ。
#[test]
fn only_nameless_and_video_formats_have_no_unit() {
    for format in formats() {
        let without = matches!(format, 0 | 66 | 101..=114) || entry(format).is_none_or(|(_, samples)| samples == Samples::Unknown);
        assert_eq!(unit(format).is_none(), without, "{format}");
    }
}

/// 覆う単位の数は、画素が増えても減らない。
#[test]
fn units_never_shrink_as_texels_grow() {
    for unit in formats().filter_map(unit) {
        let [wide, high] = unit.block.edges();
        for texels in 0..40 {
            assert_eq!((unit.across(texels), unit.down(texels)), (texels.div_ceil(wide), texels.div_ceil(high)));
        }
        assert!(unit.across(u32::MAX) >= unit.across(u32::MAX - 1));
    }
}

/// 画素ごとの形の仲間: 成分の並びの名前と、仲間の番号 (型の無い形があれば先頭)。
const GROUPS: [(&str, &[u32]); 21] = [
    ("R32G32B32A32", &[1, 2, 3, 4]),
    ("R32G32B32", &[5, 6, 7, 8]),
    ("R16G16B16A16", &[9, 10, 11, 12, 13, 14]),
    ("R32G32", &[15, 16, 17, 18]),
    ("R32G8X24", &[19, 20, 21, 22]),
    ("R10G10B10A2", &[23, 24, 25]),
    ("R11G11B10", &[26]),
    ("R8G8B8A8", &[27, 28, 29, 30, 31, 32]),
    ("R16G16", &[33, 34, 35, 36, 37, 38]),
    ("R32", &[39, 40, 41, 42, 43]),
    ("R24G8", &[44, 45, 46, 47]),
    ("R8G8", &[48, 49, 50, 51, 52]),
    ("R16", &[53, 54, 55, 56, 57, 58, 59]),
    ("R8", &[60, 61, 62, 63, 64]),
    ("A8", &[65]),
    ("R9G9B9E5", &[67]),
    ("B5G6R5", &[85]),
    ("B5G5R5A1", &[86]),
    ("R10G10B10XA2", &[89]),
    ("B8G8R8A8", &[90, 87, 91]),
    ("B8G8R8X8", &[92, 88, 93]),
];

/// 4x4 画素の塊の形の仲間と、塊のバイト数。
const SQUARES: [([u32; 3], u32); 7] =
    [([70, 71, 72], 8), ([73, 74, 75], 16), ([76, 77, 78], 16), ([79, 80, 81], 8), ([82, 83, 84], 16), ([94, 95, 96], 16), ([97, 98, 99], 16)];

/// 画素ごとの形の大きさは、成分の名前の桁の合計。2 画素の組の形 (R8G8_B8G8 と G8R8_G8B8) は組で 32 ビット。
#[test]
fn units_follow_the_channel_names() {
    for (name, members) in GROUPS {
        let bits: u32 = name.split(|letter: char| letter.is_ascii_uppercase()).filter_map(|digits| digits.parse::<u32>().ok()).sum();
        for format in members {
            assert_eq!(unit(*format), Some(Unit { bytes: bits / 8, block: Block::Texel }), "{name}");
            assert_eq!(family(*format), members[0], "{name}");
        }
    }
    for (members, bytes) in SQUARES {
        for format in members {
            assert_eq!((unit(format), family(format)), (Some(Unit { bytes, block: Block::Square }), members[0]), "{format}");
        }
    }
    for format in [68, 69] {
        assert_eq!((unit(format), family(format)), (Some(Unit { bytes: 4, block: Block::Pair }), format));
    }
}

proptest::proptest! {
    #[test]
    fn a_plain_format_serves_its_own_support(format in 0u32..0x86, bits in proptest::prelude::any::<u32>()) {
        if !typeless(format) {
            proptest::prop_assert_eq!(serves(format, Uses(bits)), support(format) & bits != 0);
        }
        proptest::prop_assert!(!serves(format, Uses(0)));
    }
}
