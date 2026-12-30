//! 能力の値の Kani ハーネス。

use sake_geom::Size;

use super::caps_on;

/// 画面の大きさの番号は画面の画素の数、長さの番号は 96 DPI での mm (四捨五入)、他の番号は測った値のまま。実機の 2 つの画面と
/// 任意の番号と値。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_caps_follow_the_screen() {
    let index: i32 = kani::any();
    let value: i32 = kani::any();
    let (width, height) = if kani::any() { (1024, 768) } else { (1920, 1080) };
    let got = caps_on(Size { width, height }, index, value);
    let rounds = |length: i32, pixels: i32| (length * 960 - pixels * 254).abs() * 2 <= 960;
    match index {
        8 | 118 => assert_eq!(got, width),
        10 | 117 => assert_eq!(got, height),
        4 => assert!(rounds(got, width)),
        6 => assert!(rounds(got, height)),
        _ => assert_eq!(got, value),
    }
}
