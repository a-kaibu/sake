//! 装置のビットマップの Kani ハーネス。

/// 画面の大きさの番号は画面の画素の数、長さの番号は 96 DPI での mm (四捨五入)、他の番号は測った値のまま。任意の番号と値。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_caps_follow_the_screen() {
    use sake::run::Screen;
    let index: i32 = kani::any();
    let value: i32 = kani::any();
    let screen: Screen = kani::any();
    let (width, height) = screen.size();
    let got = super::caps_on(screen, index, value);
    let rounds = |length: i32, pixels: i32| (length * 960 - pixels * 254).abs() * 2 <= 960;
    match index {
        8 | 118 => assert_eq!(got, width),
        10 | 117 => assert_eq!(got, height),
        4 => assert!(rounds(got, width)),
        6 => assert!(rounds(got, height)),
        _ => assert_eq!(got, value),
    }
}
