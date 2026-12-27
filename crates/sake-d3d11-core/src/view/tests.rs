//! 見え方の確かめ方の性質。受けた見え方は資源の中の番だけを見て、書いた説明から同じ見え方に戻る。

use crate::resource::Subresource;
use super::{Dimension, Range, Role, View, check, split, ten_desc};
use crate::ten::Profile;
use crate::describe::{Refused, Unmeasured, buffer, linear, plane, volume};
use crate::resource::{BIND_SHADER, Resource, Shape};
use crate::unit::{family, typeless};
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_ordered::BTreeSet;

const ROLES: [Role; 4] = [Role::Shader, Role::Target, Role::Depth, Role::Unordered];

fn role() -> impl Strategy<Value = Role> {
    (0usize..4).prop_map(|at| ROLES[at])
}

/// 見え方の付く資源: 次元・標本の数・枚の数・立方体・構造のバッファを混ぜる。
fn resource() -> impl Strategy<Value = Resource<()>> {
    // 色の形は描く先とシェーダと順番の無い見え方、深さの型の無い形は深さとシェーダ。
    let kind = prop_oneof![Just((28u32, 0xA8u32)), Just((27, 0xA8)), Just((39, 0x48)), Just((40, 0x40)), Just((41, 0xA8)), Just((71, 8))];
    prop_oneof![
        3 => (kind.clone(), 0u32..5, 1u32..14).prop_map(|((format, bind), mips, array)| plane([16, 8, mips, array, format, 1, 0, 0, bind, 0, 0])),
        2 => (0u32..5, 1u32..4).prop_map(|(mips, cubes)| plane([16, 16, mips, cubes.saturating_mul(6), 28, 1, 0, 0, 0x28, 0, 4])),
        1 => (1u32..4).prop_map(|array| plane([16, 8, 1, array, 28, 4, 0, 0, 0x28, 0, 0])),
        1 => (0u32..5, 1u32..5).prop_map(|(mips, array)| linear([16, mips, array, 28, 0, 0xA8, 0, 0])),
        1 => (0u32..5, 1u32..9).prop_map(|(mips, depth)| volume([16, 8, depth, mips, 28, 0, 0xA8, 0, 0])),
        1 => (1u32..20).prop_map(|count| buffer([count.saturating_mul(16), 0, 0x88, 0, 0x40, 16])),
        1 => (1u32..20).prop_map(|count| buffer([count.saturating_mul(16), 0, 0xA8, 0, 0x20, 0])),
    ].prop_map(|made| made.expect("受ける説明"))
}

/// 説明: 0 番の形と資源の形を多く、番の語は小さな数と全ビット 1。
fn desc() -> impl Strategy<Value = [u32; 6]> {
    let word = || prop_oneof![3 => Just(0u32), 6 => 0u32..7, 2 => Just(u32::MAX), 1 => any::<u32>()];
    (prop_oneof![4 => Just(0u32), 2 => Just(28), 2 => Just(41), 1 => Just(40), 1 => Just(39), 1 => 0u32..100], 0u32..13, [word(), word(), word(), word()]).prop_map(|(format, number, [a, b, c, d])| [format, number, a, b, c, d])
}

/// 書いた説明を、渡すときの 6 語にする。
fn asked<R: PartialEq>(view: &View<R>) -> [u32; 6] {
    let mut words = view.described().unwrap();
    words.resize(6, 0);
    words.try_into().expect("6 語より短い説明")
}

/// 見える番 (段と枚)。3D の描く先は奥行きを枚として数える。
fn seen(view: &View<u8>) -> BTreeSet<(u32, u32)> {
    let ((mip, mips), (slice, slices)) = (view.range.mips, view.range.slices);
    (0..mips).flat_map(|at| (0..slices).map(move |of| (mip.saturating_add(at), slice.saturating_add(of)))).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 受けた見え方は資源の中だけを見て、GetDesc の語から同じ見え方に戻る。
    #[test]
    fn an_accepted_view_stays_inside(role in role(), resource in resource(), desc in proptest::option::weighted(0.8, desc())) {
        if let Ok(view) = check(role, 7u8, &resource, desc) {
            prop_assert_eq!(check(role, 7, &resource, Some(asked(&view))), Ok(view));
            let ((mip, mips), (slice, slices)) = (view.range.mips, view.range.slices);
            prop_assert!(mips != 0 && slices != 0 && mip.saturating_add(mips) <= resource.mips);
            prop_assert!(role == Role::Shader || mips == 1);
            let end = slice.saturating_add(slices);
            match resource.shape {
                Shape::Buffer => {
                    let bytes = if resource.misc & 0x40 != 0 { 16 } else { crate::unit::unit(view.format).expect("単位のある形").bytes };
                    prop_assert!(end.saturating_mul(bytes) <= resource.desc[0]);
                }
                Shape::Volume => {
                    let seen = resource.at(Subresource { level: mip, slice: 0 }).expect("見える段").level.size[2];
                    prop_assert!(end <= seen);
                }
                Shape::Line | Shape::Plane => prop_assert!(end <= resource.array),
            }
            // 型の無い形のまま見るのは、生のバッファだけ。
            prop_assert!(!typeless(view.format) || resource.misc & 0x20 != 0);
            prop_assert!(resource.shape == Shape::Buffer || role == Role::Unordered || family(view.format) == family(resource.format));
        }
    }

    /// 説明を渡さない見え方は、作れるなら、シェーダなら全ての段、他は最初の段の、全ての枚を見る。
    #[test]
    fn a_view_without_a_description_sees_the_whole(role in role(), resource in resource()) {
        match check(role, 0u8, &resource, None) {
            Ok(view) => {
                prop_assert_eq!(view.range.mips, (0, if role == Role::Shader { resource.mips } else { 1 }));
                let all = match (resource.shape, role) {
                    (Shape::Buffer, _) => resource.desc[0] / 16,
                    (Shape::Volume, Role::Shader) => 1,
                    (Shape::Volume, _) => resource.levels[0].size[2],
                    (Shape::Line | Shape::Plane, _) => resource.array,
                };
                prop_assert_eq!(view.range.slices, (0, all));
                prop_assert_eq!(view.format, resource.format);
            }
            // 作れないのは、結び先が無いか、型の無い形か、生のバッファか、標本の多い順番の無い見え方だけ。
            Err(refused) => {
                prop_assert_eq!(refused, Refused::Bad);
                let bind = [8u32, 0x20, 0x40, 0x80][ROLES.iter().position(|each| *each == role).expect("種類")];
                prop_assert!(resource.bind & bind == 0 || typeless(resource.format) || resource.misc & 0x20 != 0);
            }
        }
    }
}

/// 段が 3 つの資源の全ての見え方の組で、重なりは見える番を並べて比べた答えと同じ。違う資源は重ならない。
#[test]
fn overlap_matches_the_seen_parts() {
    let resources = [plane([16, 8, 3, 4, 28, 1, 0, 0, 0x28, 0, 0]), linear([16, 3, 4, 28, 0, 0x28, 0, 0]), volume([16, 8, 4, 3, 28, 0, 0x28, 0, 0])];
    for resource in resources.map(|made| made.expect("受ける説明")) {
        let number = match resource.shape {
            Shape::Volume => 8,
            Shape::Plane => 5,
            Shape::Line | Shape::Buffer => 3,
        };
        let mut views = Vec::new();
        for [a, b, c, d] in (0u32..256).map(|bits| [bits & 3, bits >> 2 & 3, bits >> 4 & 3, bits >> 6]) {
            views.extend(check(Role::Shader, 1u8, &resource, Some([28, number, a, b, c, d])));
            views.extend(check(Role::Target, 1u8, &resource, Some([28, number, a, b, c, 0])).ok().filter(|_| d == 0));
        }
        for (one, two) in views.iter().flat_map(|one| views.iter().map(move |two| (one, two))) {
            let shared = if resource.shape == Shape::Volume {
                seen(one).iter().any(|(mip, _)| seen(two).iter().any(|(other, _)| mip == other))
            } else {
                !seen(one).is_disjoint(&seen(two))
            };
            assert_eq!(one.overlaps(two), shared, "{one:?} {two:?}");
        }
        assert!(views.len() > 20 && views.iter().all(|view| !view.overlaps(&View { resource: 2, ..*view })));
    }
    // バッファの見え方は、要素が離れていても重なる。
    let list = buffer([160, 0, 0x88, 0, 0x40, 16]).expect("受ける説明");
    let [low, high] = [[0, 1, 0, 2, 0, 0], [0, 1, 5, 2, 0, 0]].map(|desc| check(Role::Unordered, 1u8, &list, Some(desc)).expect("受ける見え方"));
    assert!(low.overlaps(&high));
}

/// 標本の多い資源の、説明を渡さない順番の無い見え方は、その次元が無いので作れない。
#[test]
fn a_sampled_plane_has_no_unordered_view() {
    let resource = plane([16, 8, 1, 1, 28, 4, 0, 0, 0xA8, 0, 0]).expect("受ける説明");
    assert_eq!(check(Role::Shader, 0, &resource, None).map(|view| view.dimension), Ok(Dimension::Sampled));
    assert_eq!(check(Role::Unordered, 0, &resource, Some([28, 6, 0, 0, 0, 0])), Err(Refused::Bad));
}

/// 受ける説明を一語だけ崩したときの答え。
#[test]
fn one_wrong_word_breaks_a_view() {
    let breaks = |role: Role, resource: &Resource<()>, whole: [u32; 6], broken: &[(usize, u32)]| {
        assert_eq!(check(role, 0u8, resource, Some(whole)).err(), None, "{whole:?}");
        for (at, to) in broken {
            let mut desc = whole;
            desc[*at] = *to;
            assert_eq!(check(role, 0u8, resource, Some(desc)).err(), Some(Refused::Bad), "{at} 番目の語を {to:#x}");
        }
    };
    let flat = plane([16, 8, 3, 12, 27, 1, 0, 0, 0xA8, 0, 0]).expect("受ける説明");
    // 2D の枚の並び: 形・次元・最初の段・段の数・最初の枚・枚の数。
    breaks(Role::Shader, &flat, [28, 5, 1, 2, 3, 9], &[(0, 27), (0, 0), (0, 41), (0, 87), (1, 0), (1, 8), (1, 9), (1, 10), (1, 12), (2, 3), (3, 0), (3, 3), (4, 12), (5, 0), (5, 10)]);
    breaks(Role::Target, &flat, [28, 5, 2, 3, 9, 0], &[(0, 41), (2, 3), (3, 12), (4, 0), (4, 10)]);
    breaks(Role::Unordered, &flat, [41, 5, 2, 3, 9, 0], &[(0, 40), (0, 54), (1, 9)]);
    let cubes = plane([16, 16, 1, 13, 28, 1, 0, 0, 8, 0, 4]).err();
    assert_eq!(cubes, Some(Refused::Bad));
    let cubes = plane([16, 16, 1, 18, 28, 1, 0, 0, 8, 0, 4]).expect("受ける説明");
    breaks(Role::Shader, &cubes, [28, 10, 0, 1, 2, 2], &[(4, 7), (5, 3), (5, 0), (5, 0x3000_0000)]);
    breaks(Role::Shader, &cubes, [28, 10, 0, 1, 0, 3], &[(5, 4)]);
    // 3D の描く先は、見る段の奥行きまで。
    let deep = volume([16, 8, 8, 4, 28, 0, 0x28, 0, 0]).expect("受ける説明");
    breaks(Role::Target, &deep, [28, 8, 2, 1, 1, 0], &[(3, 2), (4, 2), (4, 0), (2, 3), (2, 4)]);
    let depth = plane([16, 8, 2, 3, 39, 1, 0, 0, 0x48, 0, 0]).expect("受ける説明");
    // 深さの見え方は次元の後に旗がある。
    breaks(Role::Depth, &depth, [40, 4, 3, 1, 1, 2], &[(0, 41), (2, 4), (3, 2), (4, 3), (5, 3)]);
    // 構造のバッファと生のバッファ。
    let list = buffer([160, 0, 0x88, 0, 0x40, 16]).expect("受ける説明");
    breaks(Role::Shader, &list, [0, 1, 2, 8, 0, 0], &[(0, 28), (1, 4), (2, 3), (2, u32::MAX), (3, 9), (3, 0)]);
    breaks(Role::Unordered, &list, [0, 1, 2, 8, 2, 0], &[(4, 6), (4, 1)]);
    breaks(Role::Target, &buffer([160, 0, 0x20, 0, 0, 0]).expect("受ける説明"), [28, 1, 1, 39, 0, 0], &[(0, 0), (0, 39), (0, 71), (3, 40)]);
    let raw = buffer([160, 0, 0x88, 0, 0x20, 0]).expect("受ける説明");
    breaks(Role::Shader, &raw, [39, 11, 4, 36, 1, 0], &[(0, 42), (2, 2), (2, 8), (4, 0)]);
    breaks(Role::Unordered, &raw, [39, 1, 4, 36, 1, 0], &[(4, 3), (4, 0)]);
    let shared = Err(Refused::Unmeasured(Unmeasured::SharedExponent));
    assert_eq!(check(Role::Shader, 0, &raw, Some([67, 1, 0, 4, 0, 0])), shared);
}

/// 語の並びとして見えるのは、構造の並びか生の旗の要素の見え方。書かない旗は深さの見え方だけが持つ。
#[test]
fn words_and_read_only_views() {
    let list = buffer([160, 0, 0x88, 0, 0x40, 16]).expect("受ける説明");
    let raw = buffer([160, 0, 0x88, 0, 0x20, 0]).expect("受ける説明");
    let of = |role, resource, desc| check(role, 0u8, resource, Some(desc)).expect("受ける見え方");
    let words = [of(Role::Unordered, &list, [0, 1, 0, 4, 0, 0]), of(Role::Unordered, &raw, [39, 1, 0, 4, 1, 0]), of(Role::Unordered, &raw, [42, 1, 0, 4, 0, 0])].map(|view| view.words());
    assert_eq!(words, [true, true, false]);
    let depth = plane([16, 8, 1, 1, 40, 1, 0, 0, 0x40, 0, 0]).expect("受ける説明");
    assert_eq!([0, 1, 2].map(|flags| of(Role::Depth, &depth, [40, 3, flags, 0, 0, 0]).read_only()), [false, true, true]);
    assert!(!of(Role::Unordered, &list, [0, 1, 0, 4, 2, 0]).read_only());
}

#[test]
fn the_later_description_adds_the_plane() {
    let resource = plane([8, 8, 1, 3, 0x1C, 1, 0, 0, BIND_SHADER, 0, 0]).unwrap();
    for (desc, dimension) in [([0x1C, 4, 0, 1, 0, 0], Dimension::Plane), ([0x1C, 5, 0, 1, 1, 2], Dimension::Planes)] {
        let view = check(Role::Shader, 0, &resource, Some(desc)).unwrap();
        assert_eq!(view.dimension, dimension);
        let older = view.described().unwrap();
        assert_eq!(view.described_later().unwrap(), older.iter().copied().chain([0]).collect::<Vec<_>>());
    }
}

#[test]
fn a_single_sample_texture_has_sample_views_but_not_the_reverse() {
    let single = plane([8, 8, 1, 1, 0x1C, 1, 0, 0, BIND_SHADER, 0, 0]).unwrap();
    assert_eq!(check(Role::Shader, 0, &single, Some([0x1C, 6, 0, 0, 0, 0])).map(|view| view.dimension), Ok(Dimension::Sampled));
    let four = plane([8, 8, 1, 1, 0x1C, 4, 0, 0, BIND_SHADER, 0, 0]).unwrap();
    assert_eq!(check(Role::Shader, 0, &four, Some([0x1C, 4, 0, 1, 0, 0])), Err(Refused::Bad));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_plane_is_the_word_after_the_older_ones(number in 0_u32..12, words in any::<[u32; 5]>()) {
        let [a, b, c, d, e] = words;
        for role in [Role::Shader, Role::Target] {
            let (older, found) = split(role, [0x1C, number, a, b, c, d, e]);
            let at = match (role, number) {
                (Role::Shader, 4) => Some(c),
                (Role::Shader, 5) => Some(e),
                (Role::Target, 4) => Some(b),
                (Role::Target, 5) => Some(d),
                _ => None,
            };
            prop_assert_eq!(found, at.unwrap_or(0));
            prop_assert_eq!(older, if role == Role::Target { [0x1C, number, a, b, c, 0] } else { [0x1C, number, a, b, c, d] });
        }
    }
}

/// D3D10 の深さの説明には旗の語が無く、D3D11 の確かめに 0 を挟んで渡す。
#[test]
fn direct3d_10_descriptions_become_direct3d_11_ones() {
    assert_eq!(super::ten_desc(Role::Depth, [45, 3, 1, 2, 3, 0], Profile::Ten), Ok([45, 3, 0, 1, 2, 3]));
    assert_eq!(super::ten_desc(Role::Shader, [28, 4, 1, 2, 3, 4], Profile::Ten), Ok([28, 4, 1, 2, 3, 4]));
    assert_eq!(super::ten_desc(Role::Shader, [28, 11, 0, 4, 0, 0], Profile::TenOne), Err(Refused::Bad));
    assert!(super::ten_desc(Role::Shader, [28, 10, 0, 1, 0, 2], Profile::TenOne).is_ok());
    assert!(super::ten_desc(Role::Shader, [28, 10, 0, 1, 0, 2], Profile::Ten).is_err());
}

/// D3D10 の面に答えるのは、D3D10 にある種類と次元の見え方だけ (guest/d3d10view.golden)。
#[test]
fn only_direct3d_10_views_answer_direct3d_10() {
    let depth = |flags| View { role: Role::Depth, resource: 0_u32, format: 45, dimension: Dimension::Plane, range: Range { mips: (0, 1), slices: (0, 1) }, flags, count: 0 };
    assert!(depth(0).legacy(false) && !depth(3).legacy(false) && !depth(0).legacy(true));
    assert!(!View { role: Role::Unordered, flags: 0, ..depth(0) }.legacy(false));
    assert!(!View { role: Role::Shader, dimension: Dimension::Extended, ..depth(0) }.legacy(false));
}

#[test]
fn the_direct3d_10_depth_description_has_no_flags() {
    let view = View { role: Role::Depth, resource: 0_u32, format: 45, dimension: Dimension::Plane, range: Range { mips: (1, 1), slices: (0, 1) }, flags: 0, count: 0 };
    assert_eq!(view.described_ten(), Some(vec![45, 3, 1]));
}

proptest! {
    #[test]
    fn the_old_and_later_descriptions_differ_only_where_they_should(role in role(), resource in resource(), desc in proptest::option::of(desc()), other in proptest::option::of(desc())) {
        let Ok(view) = check(role, 7u8, &resource, desc) else { return Ok(()) };
        let words = view.described();
        if let (Some(words), Some(old), Some(later)) = (words, view.described_ten(), view.described_later()) {
            prop_assert_eq!(old.len().wrapping_add(usize::from(role == Role::Depth)), words.len());
            let plane = matches!(view.dimension, Dimension::Plane | Dimension::Planes);
            prop_assert_eq!(later.len(), words.len().wrapping_add(usize::from(plane)));
            prop_assert!(later.starts_with(&words));
        }
        prop_assert!(!view.read_only() || role == Role::Depth);
        prop_assert!(!view.legacy(true));
        prop_assert!(!view.legacy(false) || (role != Role::Unordered && view.dimension != Dimension::Extended && !view.read_only()));
        prop_assert!(view.overlaps(&view));
        if let Ok(second) = check(role, 7u8, &resource, other) {
            prop_assert_eq!(view.overlaps(&second), second.overlaps(&view));
        }
    }

    #[test]
    fn an_old_description_keeps_the_numbers(role in role(), desc in desc()) {
        if let Ok(words) = ten_desc(role, desc, Profile::TenOne) {
            prop_assert_eq!(&words[..2], &desc[..2]);
            prop_assert!(role.dimension(desc[1]) != Some(Dimension::Extended));
        }
    }
}
