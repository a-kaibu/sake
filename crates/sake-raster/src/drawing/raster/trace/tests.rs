//! 線の画素を、実機の記録 (guest/d3d9line.golden) と比べる。

use proptest::prelude::*;

use super::{Canvas, Channels, Corner, Trace};
use crate::drawing::{DrawWords, Pipeline};
use crate::geom::Size;

/// guest/d3d9line.c の描く先の大きさ。
const SIZE: Size<u16> = Size { width: 32, height: 16 };

/// 位置 `at` と色 `color` (A8R8G8B8) の頂点。位置は 1/256 画素へ丸める。
fn corner([x, y]: [f32; 2], color: u32) -> Corner {
    let snap = |at: f32| i64::from(crate::single::trunc_i32((at * 256.0).round_ties_even()));
    Corner { x: snap(x), y: snap(y), place: [x, y], color: color.to_le_bytes(), glow: [0; 4], uv: [0.0; 2] }
}

/// 黒い面に `ends` の線を順に描いた、黒でない画素の (y << 16 | x, 色)。
fn drawn(ends: &[[Corner; 2]]) -> Vec<(u32, u32)> {
    let mut pixels: Vec<Channels<u8>> = vec![[0; 4]; usize::from(SIZE.width).strict_mul(usize::from(SIZE.height))];
    let mut canvas = Canvas { width: SIZE.width, height: SIZE.height, alpha: false, pixels: &mut pixels };
    for [from, to] in ends {
        if let Some(trace) = Trace::new(from, to, SIZE) {
            canvas.trace(&trace);
        }
    }
    let places = (0..SIZE.height).flat_map(|y| (0..SIZE.width).map(move |x| u32::from(y) << 16 | u32::from(x)));
    places.zip(pixels).map(|(at, pixel)| (at, u32::from_le_bytes(pixel))).filter(|(_, color)| *color != 0).collect()
}

/// 記録の `name` の場面の画素。
fn measured(name: &str) -> Vec<(u32, u32)> {
    let golden = include_str!("../../../../../../guest/d3d9line.golden");
    let mut lines = golden.lines().skip_while(|line| *line != format!("{name}=0x00000000")).skip(1);
    let mut words = || -> Vec<u32> {
        let line = lines.next().unwrap();
        let list = line.split(' ').nth(2).unwrap_or_default();
        list.split(',').filter(|word| !word.is_empty()).map(|word| u32::from_str_radix(word.trim_start_matches("0x"), 16).unwrap()).collect()
    };
    let places = words();
    let colors = words();
    places.into_iter().zip(colors).collect()
}

const WHITE: u32 = 0xFFFF_FFFF;
const RED: u32 = 0xFFFF_0000;
const BLUE: u32 = 0xFF00_00FF;

/// 記録の一本の線の場面: 名前、両端の位置と色。
const SEGMENTS: [(&str, [f32; 2], [f32; 2], [u32; 2]); 20] = [
    ("flat", [2.0, 3.0], [10.0, 3.0], [WHITE; 2]),
    ("flat.back", [10.0, 5.0], [2.0, 5.0], [WHITE; 2]),
    ("upright", [4.0, 2.0], [4.0, 12.0], [WHITE; 2]),
    ("upright.back", [6.0, 12.0], [6.0, 2.0], [WHITE; 2]),
    ("diagonal", [1.0, 1.0], [12.0, 12.0], [WHITE; 2]),
    ("shallow", [1.0, 2.0], [20.0, 7.0], [WHITE; 2]),
    ("shallow.back", [20.0, 7.0], [1.0, 2.0], [WHITE; 2]),
    ("steep", [5.0, 1.0], [8.0, 14.0], [WHITE; 2]),
    ("halves", [2.5, 3.5], [11.5, 3.5], [WHITE; 2]),
    ("fractions", [2.25, 2.75], [10.75, 6.25], [WHITE; 2]),
    ("fractions.back", [10.75, 6.25], [2.25, 2.75], [WHITE; 2]),
    ("short", [3.2, 3.2], [3.4, 3.3], [WHITE; 2]),
    ("long.short", [3.6, 3.0], [4.4, 3.0], [WHITE; 2]),
    ("zero", [7.0, 7.0], [7.0, 7.0], [WHITE; 2]),
    ("outside", [-5.0, 5.0], [40.0, 9.0], [WHITE; 2]),
    ("above", [3.0, -4.0], [9.0, 20.0], [WHITE; 2]),
    ("gone", [-9.0, -9.0], [-2.0, -3.0], [WHITE; 2]),
    ("gouraud", [0.0, 4.0], [31.0, 4.0], [RED, BLUE]),
    ("gouraud.slope", [2.0, 2.0], [13.0, 9.0], [RED, BLUE]),
    ("gouraud.cut", [-8.0, 10.0], [24.0, 10.0], [RED, BLUE]),
];

#[test]
fn the_traced_pixels_are_the_measured_ones() {
    for (name, from, to, [first, second]) in SEGMENTS {
        assert_eq!(drawn(&[[corner(from, first), corner(to, second)]]), measured(name), "{name}");
    }
}

/// 続く線は、線を一本ずつ描いた画素になる。
#[test]
fn strips_are_the_measured_segments() {
    let [a, b, c, d] = [([2.0, 2.0], RED), ([12.0, 2.0], 0xFF00_FF00), ([12.0, 9.0], BLUE), ([3.0, 13.0], WHITE)].map(|(at, color)| corner(at, color));
    let strip = [[a, b], [b, c], [c, d]];
    assert_eq!(drawn(&strip), measured("strip"));
    assert_eq!(drawn(&strip), measured("no.last.strip"));
    assert_eq!(drawn(&[[a, b], [c, d]]), measured("pair"));
}

proptest! {
    /// どの線も面の中の、両端の外接の矩形の近くの画素だけを塗る。
    #[test]
    fn lines_stay_near_their_ends(ax in -40.0f32..70.0, ay in -40.0f32..50.0, bx in -40.0f32..70.0, by in -40.0f32..50.0) {
        let near = |at: u32, from: f32, to: f32| {
            let at = f32::from(u16::try_from(at).unwrap());
            at >= from.min(to) - 1.0 && at <= from.max(to) + 1.0
        };
        for (at, color) in drawn(&[[corner([ax, ay], WHITE), corner([bx, by], WHITE)]]) {
            prop_assert!(near(at & 0xFFFF, ax, bx) && near(at >> 16, ay, by), "{at:#x}");
            prop_assert_eq!(color, 0x00FF_FFFF);
        }
    }
}

/// 状態の語の描き方。テクスチャの段は装置の初めの値。
fn pipeline(blend: [u32; 3], test: [u32; 3], specular: bool) -> Pipeline {
    Pipeline::of(&DrawWords { cull: 1, blend, test, specular, color: [4, 2, 1], alpha: [2, 2, 1], address: [1, 1], filter: [1, 1] }).unwrap()
}

proptest! {
    /// 線を描く組は、混ぜもアルファの試験も二つ目の色も無く、色が違えば位置が格子の上のものだけ。
    #[test]
    fn only_plain_lines_are_traced(blend in any::<bool>(), test in any::<bool>(), specular in any::<bool>(), color in any::<u32>(), other in any::<u32>(), at in 0u16..4096) {
        let offset = f32::from(at) / 512.0;
        let ends = [corner([1.0, 2.0], color), Corner { place: [offset, 2.0], ..corner([offset, 2.0], other) }];
        let state = pipeline([u32::from(blend), 5, 6], [u32::from(test), 1, 7], specular);
        let on_grid = at % 2 == 0;
        prop_assert_eq!(state.traces(&ends), !blend && !test && !specular && (color == other || on_grid));
    }
}
