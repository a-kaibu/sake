//! 資源の説明の確かめ方の性質。受けた資源が守ることと、受ける説明を一か所だけ崩したときの答えを確かめる。

use super::{Refused, USE_SHADER, USE_TARGET, USE_UNORDERED, Unmeasured, buffer, linear, plane, surface_bind, usage_bind, volume, plane1, volume1};
use crate::formats::support;
use crate::resource::{BIND_SHADER, BIND_TARGET, BIND_UNORDERED, Resource, Shape, Usage};
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// 使い方・結び先・CPU の触り方: 受ける組を多く混ぜる。
fn access() -> impl Strategy<Value = [u32; 3]> {
    prop_oneof![
        4 => (0u32..256).prop_map(|bind| [0, bind, 0]),
        2 => Just([0, 0x28, 0]),
        2 => Just([2, 8, 0x1_0000]),
        2 => Just([3, 0, 0x3_0000]),
        1 => Just([1, 8, 0]),
        1 => (0u32..5, 0u32..512, prop_oneof![Just(0u32), Just(0x1_0000), Just(0x2_0000), Just(1)]).prop_map(|(usage, bind, cpu)| [usage, bind, cpu]),
    ]
}

/// 名のある形の番号。
fn format() -> impl Strategy<Value = u32> {
    prop_oneof![2 => Just(28u32), 1 => Just(71), 1 => Just(40), 6 => 0u32..0x88]
}

/// 辺の長さ。
fn edge() -> impl Strategy<Value = u32> {
    prop_oneof![6 => (0u32..12).prop_map(|edge| edge.saturating_mul(4)), 3 => 0u32..70, 1 => 2040u32..2060, 1 => 16380u32..16390]
}

/// 段・枚・標本の数。
fn counts() -> impl Strategy<Value = [u32; 3]> {
    (0u32..8, prop_oneof![4 => Just(1u32), 2 => 0u32..14, 1 => 2046u32..2051], prop_oneof![4 => Just(1u32), 1 => 0u32..18]).prop_map(|(mips, array, samples)| [mips, array, samples])
}

/// 測った旗。
fn misc() -> impl Strategy<Value = u32> {
    prop_oneof![6 => Just(0u32), 1 => Just(1), 2 => Just(4), 1 => Just(0x80), 1 => any::<u32>()]
}

/// どの資源も守ること: 番は段と枚の数だけあり、中身の中に並び、書いた説明は数え直した段の数を持つ。
fn sound(resource: &Resource<()>) {
    let total = resource.total().expect("受けた資源の大きさ");
    assert_eq!(u32::try_from(resource.levels.len()), Ok(resource.mips));
    assert!(resource.mips >= 1 && resource.array >= 1);
    assert_eq!(resource.part(resource.subs()), None);
    for sub in [0, resource.subs() / 2, resource.subs().saturating_sub(1)] {
        let part = resource.part(sub).expect("中の番");
        let [_, _, depth] = part.level.size;
        assert!(part.offset.saturating_add(part.level.slice.saturating_mul(depth)) <= total);
    }
    match resource.usage {
        Usage::Default => {}
        Usage::Immutable => assert_eq!(resource.cpu, 0),
        Usage::Dynamic => assert_eq!((resource.cpu, resource.bind & 0xF0, resource.subs()), (0x1_0000, 0, 1)),
        Usage::Staging => assert_eq!(resource.bind, 0),
    }
}

/// テクスチャも守ること: 段の終わりは寸法の全てが 1 の段より先へ行かず、寸法は形の区画の倍数。
fn sound_texture(resource: &Resource<()>, room: u32) {
    sound(resource);
    assert!(support(resource.format) & room != 0);
    let (first, last) = (resource.levels[0].size, resource.levels[resource.levels.len().saturating_sub(1)].size);
    let [wide, high] = resource.unit.block.edges();
    assert!(first[0].is_multiple_of(wide) && first[1].is_multiple_of(high));
    if resource.mips > 1 {
        let before = resource.levels[resource.levels.len().saturating_sub(2)].size;
        assert!(before != [1; 3] && last != before);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn bindings_follow_the_usage_bits(usage in any::<u32>()) {
        let bind = usage_bind(usage);
        prop_assert_eq!(bind & BIND_SHADER != 0, usage & USE_SHADER != 0);
        prop_assert_eq!(bind & BIND_TARGET != 0, usage & USE_TARGET != 0);
        prop_assert_eq!(bind & BIND_UNORDERED != 0, usage & USE_UNORDERED != 0);
        prop_assert_eq!(bind & !(BIND_SHADER | BIND_TARGET | BIND_UNORDERED), 0);
    }

    /// 受けた 2D のテクスチャの説明は、もう一度渡しても同じ資源になる。
    #[test]
    fn a_plane_is_sound([width, height] in [edge(), edge()], square in any::<bool>(), [mips, array, samples] in counts(), format in format(), [usage, bind, cpu] in access(), misc in misc()) {
        let height = if square { width } else { height };
        let desc = [width, height, mips, array, format, samples, 0, usage, bind, cpu, misc];
        if let Ok(found) = plane(desc) {
            sound_texture(&found, 0x20);
            prop_assert_eq!(found.shape, Shape::Plane);
            let again: [u32; 11] = found.desc.clone().try_into().expect("11 語");
            prop_assert_eq!(again, [width, height, found.mips, array, format, samples, 0, usage, bind, cpu, misc]);
            prop_assert_eq!(plane(again).map(|same| (same.desc, same.levels)), Ok((found.desc.clone(), found.levels.clone())));
            prop_assert!(samples == 1 || (found.mips == 1 && cpu == 0));
            prop_assert!(misc & 4 == 0 || (width == height && array % 6 == 0));
            // 質の段は一つなので、質 1 はどの標本の数でも拒む。
            let mut graded = again;
            graded[6] = 1;
            prop_assert_eq!(plane(graded).err(), Some(Refused::Bad));
        }
    }

    /// 受けた 1D と 3D のテクスチャも、もう一度渡して同じ資源になる。
    #[test]
    fn a_line_and_a_volume_are_sound(size in [edge(), edge(), edge()], [mips, array, _] in counts(), format in format(), [usage, bind, cpu] in access(), misc in misc()) {
        let [width, height, depth] = size;
        if let Ok(found) = linear([width, mips, array, format, usage, bind, cpu, misc]) {
            sound_texture(&found, 0x10);
            let again: [u32; 8] = found.desc.clone().try_into().expect("8 語");
            prop_assert_eq!(again, [width, found.mips, array, format, usage, bind, cpu, misc]);
            prop_assert_eq!(linear(again).map(|same| same.levels), Ok(found.levels.clone()));
        }
        if let Ok(found) = volume([width, height, depth, mips, format, usage, bind, cpu, misc]) {
            sound_texture(&found, 0x40);
            prop_assert_eq!((found.array, found.levels[0].size), (1, size));
            let again: [u32; 9] = found.desc.clone().try_into().expect("9 語");
            prop_assert_eq!(again, [width, height, depth, found.mips, format, usage, bind, cpu, misc]);
            prop_assert_eq!(volume(again).map(|same| same.levels), Ok(found.levels.clone()));
        }
    }

    /// 受けたバッファは一つの番で、構造の歩幅は構造のバッファだけに残る。
    #[test]
    fn a_buffer_is_sound(size in 0u32..300, [usage, bind, cpu] in access(), misc in prop_oneof![3 => Just(0u32), 1 => Just(0x20), 2 => Just(0x40), 1 => Just(0x60)], stride in 0u32..40) {
        if let Ok(found) = buffer([size, usage, bind, cpu, misc, stride]) {
            sound(&found);
            let structured = misc & 0x40 != 0;
            prop_assert_eq!((found.subs(), found.total()), (1, Some(size)));
            prop_assert_eq!(&found.desc, &[size, usage, bind, cpu, misc, if structured { stride } else { 0 }]);
            prop_assert!(size != 0 && (bind & 4 == 0 || (bind == 4 && size % 16 == 0)));
            prop_assert!(!structured || (misc == 0x40 && stride % 4 == 0 && size.is_multiple_of(stride)));
        }
    }
}

/// `whole` は受け、`at` 番目の語を `to` に替えると `answer` になる。
fn breaks<const N: usize>(check: fn([u32; N]) -> Result<Resource<()>, Refused>, whole: [u32; N], broken: &[(usize, u32, Refused)]) {
    assert_eq!(check(whole).err(), None, "{whole:?}");
    for (at, to, answer) in broken {
        let mut desc = whole;
        desc[*at] = *to;
        assert_eq!(check(desc).err(), Some(*answer), "{at} 番目の語を {to:#x}");
    }
}

/// 2D のテクスチャの、一か所だけの誤り。
#[test]
fn one_wrong_word_breaks_a_plane() {
    use Refused::Bad;
    let odd = |case| Refused::Unmeasured(case);
    // 64x64 の描く先とシェーダの資源、縮小した段を作る。
    breaks(plane, [64, 64, 0, 1, 28, 1, 0, 0, 0x28, 0, 1], &[
        (0, 0, Bad), (1, 0, Bad), (0, 16386, odd(Unmeasured::HugeTexture)), (1, 16386, odd(Unmeasured::HugeTexture)),
        (2, 8, Bad), (3, 0, Bad), (3, 2049, Bad), (4, 0, Bad), (4, 71, Bad), (4, 0x86, Bad), (5, 0, Bad), (5, 3, Bad), (5, 32, Bad), (5, 4, Bad), (6, 1, Bad),
        (7, 2, Bad), (7, 3, Bad), (7, 4, Bad), (8, 8, Bad), (8, 0x20, Bad), (8, 0x68, Bad), (8, 0x29, Bad), (8, 0x228, odd(Unmeasured::TextureFlags)),
        (9, 1, odd(Unmeasured::TextureFlags)), (10, 5, Bad), (10, 3, odd(Unmeasured::TextureFlags)),
    ]);
    // 立方体。
    breaks(plane, [64, 64, 1, 12, 28, 1, 0, 0, 8, 0, 4], &[(0, 60, Bad), (1, 60, Bad), (3, 7, Bad), (3, 0, Bad)]);
    // 圧縮した形。
    breaks(plane, [16, 8, 1, 1, 71, 1, 0, 0, 8, 0, 0], &[(0, 18, Bad), (1, 9, Bad), (8, 0x20, Bad), (8, 0x40, Bad), (8, 0x80, Bad)]);
    // 深さの面にも順番の無い見え方にもなる型の無い形は、両方にはならない。描く先を受けるだけの形は、縮小した段を作れない。
    breaks(plane, [16, 8, 1, 1, 39, 1, 0, 0, 0x40, 0, 0], &[(8, 0xC0, Bad), (8, 0x60, Bad)]);
    breaks(plane, [16, 8, 1, 1, 0x59, 1, 0, 0, 0x28, 0, 0], &[(10, 1, Bad)]);
    // 標本が四つの描く先。
    breaks(plane, [16, 8, 1, 1, 28, 4, 0, 0, 0x20, 0, 0], &[(2, 2, Bad), (2, 0, Bad), (9, 0x1_0000, Bad), (4, 71, Bad)]);
    // 書き換えるテクスチャ。
    breaks(plane, [16, 8, 1, 1, 28, 1, 0, 2, 8, 0x1_0000, 0], &[(2, 2, Bad), (3, 2, Bad), (8, 0x28, Bad), (8, 0, Bad), (9, 0, Bad), (9, 0x3_0000, Bad)]);
    // 動画の形は画素の単位が無い。大きさの尽きる資源。
    assert_eq!(plane([16, 16, 1, 1, 103, 1, 0, 0, 8, 0, 0]).err(), Some(odd(Unmeasured::VideoFormat)));
    assert_eq!(plane([16384, 16384, 1, 2048, 2, 1, 0, 0, 8, 0, 0]).err(), Some(Refused::TooBig));
}

/// 1D・3D のテクスチャとバッファの、一か所だけの誤り。
#[test]
fn one_wrong_word_breaks_the_others() {
    use Refused::Bad;
    breaks(linear, [16384, 1, 2048, 28, 0, 8, 0, 0], &[(0, 16385, Bad), (0, 0, Bad), (1, 16, Bad), (2, 2049, Bad), (3, 71, Bad), (7, 4, Bad)]);
    breaks(volume, [2048, 8, 8, 1, 28, 0, 8, 0, 0], &[(0, 2049, Bad), (1, 2049, Bad), (2, 2049, Bad), (2, 0, Bad), (3, 13, Bad), (6, 0x40, Bad), (8, 4, Bad)]);
    breaks(buffer, [64, 0, 4, 0, 0, 0], &[(0, 0, Bad), (0, 72, Bad), (1, 3, Bad), (2, 5, Bad), (2, 0x44, Bad), (3, 0x1_0000, Bad), (4, 0x20, Bad), (4, 0x40, Bad), (4, 1, Refused::Unmeasured(Unmeasured::BufferFlags)), (2, 0x204, Refused::Unmeasured(Unmeasured::BufferFlags))]);
    breaks(buffer, [64, 0, 8, 0, 0x40, 16], &[(0, 72, Bad), (4, 0x60, Bad), (5, 0, Bad), (5, 2, Bad), (5, 64 * 64, Bad), (5, 24, Bad)]);
    breaks(buffer, [4096, 0, 8, 0, 0x40, 2048], &[(5, 4096, Bad)]);
}

/// 結び先の旗が使い道の表に無くても、実機が受ける形がある。
#[test]
fn a_few_formats_bind_beyond_the_table() {
    let bound = |format, bind| plane([16, 16, 1, 1, format, 1, 0, 0, bind, 0, 0]).is_ok();
    let line = |format, bind| linear([16, 1, 1, format, 0, bind, 0, 0]).is_ok();
    // B8G8R8X8_TYPELESS はどの次元でも、sRGB の二つは 2D だけが順番の無い見え方を受ける。
    assert_eq!([bound(0x5C, 0x80), line(0x5C, 0x80), bound(0x1D, 0x80), line(0x1D, 0x80), bound(0x5B, 0x80), line(0x5B, 0x80)], [true, true, true, false, true, false]);
    // R10G10B10_XR_BIAS_A2 は深さの他を受ける。
    assert_eq!([8, 0x20, 0x80, 0x40].map(|bind| bound(0x59, bind)), [true, true, true, false]);
    assert!(!bound(0x58, 0x80));
}

/// 受ける使い道の結び先は旗ごとの結び先の和で、拒む旗と測っていない旗は他の旗と組んでも同じ答え。
#[test]
fn surface_binds_add_up() {
    let whole = |usage: u32| (0..12).map(|bit| 1u32 << bit).filter(|flag| usage & flag != 0).try_fold(Ok(0), |sum, flag| match (sum, surface_bind(flag)?) {
        (Ok(sum), Ok(bind)) => Some(Ok(sum | bind)),
        (Err(refused), _) | (_, Err(refused)) => Some(Err(refused)),
    });
    for usage in 0..0x1000 {
        assert_eq!(surface_bind(usage), whole(usage), "{usage:#x}");
    }
    assert_eq!([0x10, 0x20, 0x400, 0x80, 0x100].map(surface_bind), [BIND_SHADER, BIND_TARGET, BIND_UNORDERED, 0, 0].map(|bind| Some(Ok(bind))));
    assert_eq!([0x40, 0x200].map(surface_bind), [Some(Err(Refused::Bad)); 2]);
    assert_eq!([0x8, 0x800].map(surface_bind), [None; 2]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_default_texture_takes_no_layout(layout in any::<u32>(), usage in 0_u32..4) {
        let (bind, cpu) = match usage {
            0 | 1 => (BIND_SHADER, 0),
            2 => (BIND_SHADER, 0x10000),
            _ => (0, 0x20000),
        };
        let flat = plane1([8, 8, 1, 1, 0x1C, 1, 0, usage, bind, cpu, 0, layout]).map(|made| made.layout);
        let solid = volume1([4, 4, 4, 1, 0x1C, usage, bind, cpu, 0, layout]).map(|made| made.layout);
        let expected = if usage == 0 && layout != 0 { Err(Refused::Bad) } else { Ok(layout) };
        prop_assert_eq!(flat, expected);
        prop_assert_eq!(solid, expected);
    }
}

proptest! {
    #[test]
    fn a_surface_is_bound_only_by_known_uses(usage in 0u32..0x1000) {
        match surface_bind(usage) {
            None => prop_assert!(usage & !0x7F0 != 0),
            Some(Err(refused)) => prop_assert!(usage & 0x240 != 0 && refused == Refused::Bad),
            Some(Ok(bind)) => {
                prop_assert!(usage & !0x5B0 == 0);
                prop_assert_eq!(bind, usage_bind(usage));
            }
        }
    }
}

proptest! {
    #[test]
    fn an_allocation_is_the_total_size_while_it_fits(width in 1u32..16385, height in 1u32..16385, array in 1u32..64) {
        if let Ok(resource) = plane([width, height, 1, array, 2, 1, 0, 0, 8, 0, 0]) {
            prop_assert_eq!(resource.allocation(), resource.total().filter(|len| *len < 0x8000_0000));
        }
    }
}
