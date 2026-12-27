//! 写し方の表と、面としての説明。

use crate::map::MapTarget;
use super::{Access, allowed, described, mapping, openable};
use crate::describe::{buffer, linear, plane, volume};
use crate::resource::{Shape, Usage};

/// D3D11_CPU_ACCESS_WRITE と D3D11_CPU_ACCESS_READ。
const ACCESS: [u32; 4] = [0, 0x1_0000, 0x2_0000, 0x3_0000];

/// 使い方ごとの、写せる写し方 (READ 1・WRITE 2・READ_WRITE 3・WRITE_DISCARD 4・WRITE_NO_OVERWRITE 5)。
#[test]
fn each_usage_maps_its_kinds() {
    let kinds = |usage: Usage, cpu: u32| (0..8).filter(|kind| allowed(MapTarget { shape: Shape::Buffer, usage, cpu }, *kind)).collect::<Vec<u32>>();
    assert_eq!(ACCESS.map(|cpu| kinds(Usage::Staging, cpu)), [vec![], vec![2], vec![1], vec![1, 2, 3]]);
    assert_eq!(ACCESS.map(|cpu| kinds(Usage::Dynamic, cpu)), [const { [4, 5] }; 4].map(Vec::from));
    for usage in [Usage::Default, Usage::Immutable] {
        assert_eq!(ACCESS.map(|cpu| kinds(usage, cpu)), [const { Vec::new() }; 4]);
    }
}

/// テクスチャは WRITE_NO_OVERWRITE で写せない (guest/d3d11nooverwrite.golden)。
#[test]
fn only_buffers_map_without_overwriting() {
    for shape in [Shape::Line, Shape::Plane, Shape::Volume] {
        assert!(allowed(MapTarget { shape, usage: Usage::Dynamic, cpu: 0x1_0000 }, 4) && !allowed(MapTarget { shape, usage: Usage::Dynamic, cpu: 0x1_0000 }, 5));
    }
}

/// DXGI_MAP の旗 (READ 1・WRITE 2・DISCARD 4) と、D3D11_MAP の写し方。
#[test]
fn surface_flags_become_kinds() {
    let found = |usage: Usage| [0, 1, 2, 3, 4, 5, 6, 7, 8, 10].map(|flags| mapping(usage, flags));
    assert_eq!(found(Usage::Staging), [None, Some(1), Some(2), Some(3), None, None, None, None, Some(0), Some(2)]);
    assert_eq!(found(Usage::Dynamic), [None, None, Some(2), None, None, None, Some(4), None, Some(0), Some(2)]);
    assert_eq!([found(Usage::Default), found(Usage::Immutable)], [[None; 10]; 2]);
}

/// 面の説明は、幅・高さ・形・標本の数・質。3D のテクスチャは面にならない。
#[test]
fn a_surface_describes_its_resource() {
    let plane = plane([16, 8, 1, 1, 28, 4, 1, 0, 0x28, 0, 0]).or_else(|_| plane([16, 8, 1, 1, 28, 4, 0, 0, 0x28, 0, 0])).expect("受ける説明");
    assert_eq!(described(&plane), Some([16, 8, 28, 4, plane.desc[6]]));
    let line = linear([16, 1, 1, 41, 0, 8, 0, 0]).expect("受ける説明");
    assert_eq!(described(&line), Some([16, 1, 41, 1, 0]));
    let bytes = buffer([64, 0, 8, 0, 0, 0]).expect("受ける説明");
    assert_eq!(described(&bytes), Some([64, 1, 0, 1, 0]));
    assert_eq!(described(&volume([4, 4, 4, 1, 28, 0, 8, 0, 0]).expect("受ける説明")), None);
}

#[test]
fn a_null_map_opens_only_default_textures_the_cpu_may_use() {
    for (cpu, open) in ACCESS.into_iter().zip([[false, false, false], [false, true, false], [true, false, false], [true, true, true]]) {
        for (access, expected) in [Access::Read, Access::Write, Access::Both].into_iter().zip(open) {
            assert_eq!(openable(Shape::Plane, Usage::Default, cpu, access), expected);
            assert!(!openable(Shape::Buffer, Usage::Default, cpu, access));
            assert!(!openable(Shape::Plane, Usage::Staging, cpu, access));
        }
    }
}

proptest::proptest! {
    #[test]
    fn a_null_map_needs_every_access_it_reads_or_writes(cpu in 0u32..0x4_0000, kind in 1u32..4) {
        let access = Access::of(kind).expect("3 まで");
        let opened = openable(Shape::Plane, Usage::Default, cpu, access);
        let readable = kind == 2 || cpu & 0x2_0000 != 0;
        let writable = kind == 1 || cpu & 0x1_0000 != 0;
        proptest::prop_assert_eq!(opened, readable && writable);
        proptest::prop_assert!(!openable(Shape::Buffer, Usage::Default, cpu, access));
    }
}
