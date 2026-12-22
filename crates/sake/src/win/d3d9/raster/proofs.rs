//! 画素の丸めの Kani の証明。

/// 端数の無い画素の丸めは、32 ビットのどの分子でも最も近い整数で、255 で止まる。分母が奇数なので、ちょうど半分は無い。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_whole_rounding() {
    let part: u32 = kani::any();
    let made = u64::from(super::whole::nearest(part));
    let (part, whole) = (u64::from(part), 255 * 255);
    if made < 255 {
        assert!(2 * part.abs_diff(made * whole) < whole);
    } else {
        assert!(2 * part + whole > 2 * 255 * whole);
    }
}

/// アルファのある面の混ぜは、透けない色なら元の色、透明な色なら先の色のままで、他は正確な値との差が 1 より小さい。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_layered_values() {
    let (source, under, alpha): (u8, u8, u8) = kani::any();
    let made = super::whole::layer(source, under, alpha, true);
    assert!(alpha != 255 || made == source);
    assert!(alpha != 0 || made == under);
    let exact = u32::from(source) * u32::from(alpha) + u32::from(under) * (255 - u32::from(alpha));
    assert!((u32::from(made) * 255).abs_diff(exact) < 255);
    let added = super::whole::layer(source, under, alpha, false);
    assert!(added >= under && (alpha != 0 || added == under));
}
