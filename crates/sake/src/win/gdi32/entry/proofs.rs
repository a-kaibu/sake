//! 色表の番号を選ぶ規則の証明。

use super::{Depth, Quad, Rgb, cell_index, hatch_raw, solid_raw};
use crate::win::gdi32::device::WHITE;

fn colors<const COUNT: usize>() -> [Quad; COUNT] {
    let bytes: [[u8; 4]; COUNT] = kani::any();
    bytes.map(Quad::from_bytes)
}

/// 直の色から 8 ビットへ: 任意の三色の色表で、答えは同じます (各色の上の 5 ビット) の色で、ますの真ん中にそれより近い色も、
/// 同じ近さの前の色も無い。答えが無いのは同じますの色が無いときだけ。
#[kani::proof]
#[kani::unwind(5)]
#[kani::solver(cadical)]
fn gdi_cell_index() {
    let palette = colors::<3>();
    let (red, green, blue): (u8, u8, u8) = kani::any();
    let inside = |quad: Quad| quad.rgb().red >> 3 == red >> 3 && quad.rgb().green >> 3 == green >> 3 && quad.rgb().blue >> 3 == blue >> 3;
    let middle = Rgb { red: (red & 0xF8) + 4, green: (green & 0xF8) + 4, blue: (blue & 0xF8) + 4 };
    let other: usize = kani::any();
    kani::assume(other < 3);
    match cell_index(Rgb { red, green, blue }, &palette) {
        None => assert!(!inside(palette[other])),
        Some(index) => {
            let index = index as usize;
            assert!(inside(palette[index]));
            if inside(palette[other]) {
                let (best, rival) = (middle.distance(palette[index].rgb()), middle.distance(palette[other].rgb()));
                assert!(best < rival || (best == rival && index <= other));
            }
        }
    }
}

/// 2 色の面の一色: 任意の二色の色表で、色表にある色はその色の前の番号、無い色は白だけが白に近い方で、他はもう一方。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(cadical)]
fn gdi_solid_in_two_colors() {
    let palette = colors::<2>();
    let (red, green, blue): (u8, u8, u8) = kani::any();
    let color = Rgb { red, green, blue };
    let raw = solid_raw(color, Depth::Indexed1, &palette);
    let light = u32::from(WHITE.distance(palette[1].rgb()) < WHITE.distance(palette[0].rgb()));
    let expected = if palette[0].rgb() == color {
        0
    } else if palette[1].rgb() == color {
        1
    } else if color == WHITE {
        light
    } else {
        1 - light
    };
    assert!(raw == Some(expected));
}

/// 2 色の面の網かけ: 任意の二色の色表で、背景は近い方 (同じ近さなら前) の番号、線は色が違えば必ずもう一方。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(cadical)]
fn gdi_hatch_in_two_colors() {
    let palette = colors::<2>();
    let [fore, back]: [Rgb; 2] = {
        let bytes: [[u8; 3]; 2] = kani::any();
        bytes.map(|[red, green, blue]| Rgb { red, green, blue })
    };
    let ground = u32::from(back.distance(palette[1].rgb()) < back.distance(palette[0].rgb()));
    let Some([line, rest]) = hatch_raw(fore, back, Depth::Indexed1, &palette) else { panic!("色表がある") };
    assert!(rest == ground);
    assert!(line == if fore == back { ground } else { 1 - ground });
}
