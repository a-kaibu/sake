//! 網かけの明るさとしきい値の証明。

use super::{BLUE, GREEN, RED, THRESHOLDS, kept, level, tone, white};
use super::Channels;
use sake_geom::Point;
use sake_raster::color::Rgb;

/// 三つの明るさの表は、0 から始まって減らず、最後の値の和が 65535 (どの色の和も 16 ビットからあふれない)。
/// 全ての色の明るさは、その三つの値の和の上の 8 ビット。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(cadical)]
fn gdi_halftone_level() {
    let at: u8 = kani::any();
    for table in [&RED, &GREEN, &BLUE] {
        assert!(table[0] == 0);
        assert!(at == 255 || table[usize::from(at)] <= table[usize::from(at) + 1]);
        assert!(table[usize::from(at)] <= table[255]);
    }
    assert!(u32::from(RED[255]) + u32::from(GREEN[255]) + u32::from(BLUE[255]) == 65535);
    let (red, green, blue): (u8, u8, u8) = kani::any();
    let (one, two, three) = (RED[usize::from(red)], GREEN[usize::from(green)], BLUE[usize::from(blue)]);
    kani::assume(one <= RED[255] && two <= GREEN[255] && three <= BLUE[255]);
    assert!(u32::from(level(Rgb { red, green, blue })) == (u32::from(one) + u32::from(two) + u32::from(three)) >> 8);
}

/// 全ての位置で、黒は黒、白 (16 ビットの形式で一番明るい色も) は白のまま。位置は 16 で折り返す。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn gdi_halftone_ends() {
    let (x, y): (u32, u32) = kani::any();
    let from = match kani::any::<u8>() {
        0 => Channels::Rgb555,
        1 => Channels::Rgb565,
        _ => Channels::Full,
    };
    assert!(!white(tone(Rgb { red: 0, green: 0, blue: 0 }, from), Point { x, y }));
    let lightest = Rgb { red: 255, green: 255, blue: 255 };
    assert!(white(tone(lightest, from), Point { x, y }));
    let (red, green, blue): (u8, u8, u8) = kani::any();
    let color = Rgb { red, green, blue };
    assert!(white(tone(color, from), Point { x, y }) == (level(kept(color, from)) >= THRESHOLDS[(y % 16) as usize][(x % 16) as usize]));
}
