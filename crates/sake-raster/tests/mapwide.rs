//! 写像の計算が、x64 の Windows の LPtoDP と DPtoLP の答え (guest/mapbigwide.golden・guest/mapmovewide.golden) と一致することを確かめる。

use sake_raster::gdi::figure::Sixteenths;
use sake_raster::geom::{Point, Size};
use sake_raster::gdi::map::{Bits, Graphics, Mapping, Matrix, Mode, Modify, Side};

/// guest/pathmap.h の stretches: ウィンドウとビューポートの伸幅、ウィンドウとビューポートの原点。
const STRETCHES: [[(i32, i32); 4]; 8] = [
    [(3, 3), (2, 2), (0, 0), (0, 0)],
    [(2, 5), (3, 3), (0, 0), (0, 0)],
    [(16, 16), (1, 1), (0, 0), (0, 0)],
    [(16, 16), (-1, 1), (0, 0), (0, 0)],
    [(7, 7), (10, 10), (5, -3), (4, 9)],
    [(1, 1), (-2, 3), (0, 0), (40, 0)],
    [(10, 7), (33, -100), (-4, 11), (0, 300)],
    [(1, 1), (1, 1), (7, -8), (2, 5)],
];

/// guest/pathmap.h の worlds。
const WORLDS: [Matrix; 8] = [
    [1.5, 0.0, 0.0, 0.5, 0.0, 0.0],
    [0.0, 1.0, -1.0, 0.0, 60.0, 0.0],
    [0.866_025_4, 0.5, -0.5, 0.866_025_4, 20.25, 3.5],
    [1.0, 0.0, 0.5, 1.0, 0.0, 0.0],
    [-1.0, 0.0, 0.0, 1.0, 70.0, 0.0],
    [1.0, 0.0, 0.0, 1.0, 0.3, 0.6],
    [2.7, 0.3, -0.4, 1.9, 0.0, 0.0],
    [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
];

/// guest/mapbig.c の values。
const LARGE: [i32; 19] = [
    16_777_217, 16_777_219, 33_554_435, 50_331_653, 67_108_871, 100_663_309, 134_217_721, 134_217_727, 134_217_735, 200_000_003, 268_435_473, 536_870_951, 1_000_000_007, 1_073_741_840, 1_073_741_888, 1_073_741_889, 1_500_000_001,
    2_147_483_100, 2_147_483_647,
];

/// guest/mapmove.c の moves と values。
const MOVES: [(f32, f32); 10] = [(0.3, 0.6), (-0.3, -0.6), (0.5, -0.5), (0.468_75, 0.531_25), (-0.468_75, -0.531_25), (1.5, -1.5), (2.7, -7.2), (100.96, -100.04), (0.03, 0.97), (7.49, -7.51)];
const NEAR: [i32; 10] = [0, 1, -1, 7, -9, 1000, -1001, 16_777_217, -16_777_219, 134_217_735];

/// 「種類.a.b.c=返り値 x,y」の行。
fn row(line: &str) -> Option<(&str, [usize; 3], (i32, i32))> {
    let (name, answer) = line.trim_end().split_once('=')?;
    let mut parts = name.split('.');
    let kind = parts.next()?;
    let mut number = || parts.next()?.parse().ok();
    let numbers = [number()?, number()?, number()?];
    let (x, y) = answer.split_once(' ')?.1.split_once(',')?;
    Some((kind, numbers, (x.parse().ok()?, y.parse().ok()?)))
}

/// 記録の並びの点。
const fn at((x, y): (i32, i32)) -> Point<i32> {
    Point { x, y }
}

/// 記録の並びの伸幅。
const fn extent((width, height): (i32, i32)) -> Size<i32> {
    Size { width, height }
}

/// guest/mapbig.c の place。
fn placed(map: usize) -> Mapping {
    let mut mapping = Mapping::INITIAL;
    if let Some([window, viewport, window_origin, viewport_origin]) = STRETCHES.get(map) {
        mapping.set_mode(Mode::Anisotropic, Size { width: 1024, height: 768 });
        assert!(mapping.set_extent(Side::Window, extent(*window)).is_ok() && mapping.set_extent(Side::Viewport, extent(*viewport)).is_ok());
        mapping.set_origin(Side::Window, at(*window_origin));
        mapping.set_origin(Side::Viewport, at(*viewport_origin));
    } else if let Some(world) = map.checked_sub(STRETCHES.len()).and_then(|at| WORLDS.get(at)) {
        mapping.set_graphics(Graphics::Advanced);
        assert!(mapping.set_world(*world));
    }
    mapping
}

/// guest/mapmove.c の put_world。
fn moved((x, y): (f32, f32), turn: usize) -> Mapping {
    let mut mapping = Mapping::INITIAL;
    mapping.set_graphics(Graphics::Advanced);
    let scale = |by: f32| [by, 0.0, 0.0, by, 0.0, 0.0];
    let by = if turn == 2 {
        assert!(mapping.modify_world(scale(2.0), Modify::After));
        0.5
    } else {
        1.0
    };
    let [a, b, c, d, ..] = scale(by);
    let world = [a, b, c, d, x, y];
    assert!(if turn == 0 { mapping.set_world(world) } else { mapping.modify_world(world, Modify::After) });
    mapping
}

/// 記録の `lp` と `dp` と `get` の行の数。どの行も、`of` の写像と点の答えと一致する。`get` は記録した点を GetPath が戻した点。
fn matched(golden: &str, of: impl Fn([usize; 3]) -> (Mapping, (i32, i32))) -> usize {
    let rows: Vec<_> = golden.lines().filter_map(row).filter(|(kind, ..)| *kind != "line").collect();
    for (kind, numbers, answer) in &rows {
        let (map, point) = of(*numbers);
        let ours = match *kind {
            "lp" => Some(map.to_device(at(point), Bits::Wide)),
            "dp" => map.to_logical(at(point)),
            _ => {
                let (x, y) = map.to_fixed(at(point), Bits::Wide);
                i32::try_from(x).ok().zip(i32::try_from(y).ok()).and_then(|spot| map.fixed_to_logical(Sixteenths(at(spot))))
            }
        };
        assert_eq!(ours, Some(at(*answer)), "{kind}{numbers:?} {point:?}");
    }
    rows.len()
}

#[test]
fn large_points_map_as_on_windows() {
    let golden = include_str!("../../../guest/mapbigwide.golden");
    let count = matched(golden, |[map, value, turn]| {
        let x = if turn == 1 { -LARGE[value] } else { LARGE[value] };
        (placed(map), (x, if turn == 1 { 7 } else { -7 } - x / 2))
    });
    assert_eq!(count, 14 * 19 * 2 * 2);
}

#[test]
fn small_slides_round_as_on_windows() {
    let golden = include_str!("../../../guest/mapmovewide.golden");
    let count = matched(golden, |[place, value, turn]| (moved(MOVES[place], turn), (NEAR[value], 3 - NEAR[value])));
    assert_eq!(count, 10 * 10 * 3 * 3);
}
