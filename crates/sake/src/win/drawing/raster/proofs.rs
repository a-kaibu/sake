//! 画素の丸めの Kani の証明。

/// 端数の無い画素の丸めは、二つの 8 ビットの積の和になりうるどの分子でも最も近い整数。分母が奇数なので、ちょうど半分は無い。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_whole_rounding() {
    let part: u16 = kani::any();
    kani::assume(part <= 255 * 255);
    let made = u32::from(super::whole::nearest(part));
    assert!(2 * u32::from(part).abs_diff(made * 255) < 255);
}

/// アルファのある面の混ぜは、どの二つの値でも、透けない色なら元の色、透明な色なら先の色のまま。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_layered_values() {
    let (source, under): (u8, u8) = kani::any();
    assert_eq!(super::whole::layer(source, under, 255, true), source);
    assert_eq!(super::whole::layer(source, under, 0, true), under);
    assert_eq!(super::whole::layer(source, under, 0, false), under);
    assert_eq!(super::whole::layer(source, under, 255, false), source.saturating_add(under));
}
