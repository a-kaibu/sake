//! 画素のバイトの計算の証明。

use super::Level;
use super::*;

/// 全ての数: 収めた数は 0 から 1 で、その中の数は変わらない。NaN は 0。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_shares() {
    let value = Real::from_bits(kani::any());
    let held = share(value);
    assert!(Real::ZERO.at_most(held) && held.at_most(Real::ONE));
    if Real::ZERO.at_most(value) && value.at_most(Real::ONE) {
        assert!(held.equals(value));
    }
    if !value.at_most(value) {
        assert!(held.is_zero());
    }
}

/// 全てのバイト: 濃さを掛けたバイトは正確な積から半分までしか離れず、濃さ 255 は変えず、0 は消す。重ねる色が透けなければその色になり、完全に
/// 透ければ下の画素のまま。
#[kani::proof]
#[kani::unwind(5)]
fn d2d_bytes_scale() {
    let (value, level): (u8, u8) = (kani::any(), kani::any());
    let held = part(value, Level(level));
    assert!((i32::from(held) * 255 - i32::from(value) * i32::from(level)).abs() <= 127);
    assert!(part(value, Level(255)) == value && part(value, Level(0)) == 0);
    let below: Pixel = kani::any();
    assert!(scaled(below, 255) == below && scaled([value; 4], level) == [held; 4]);
    let [blue, green, red, _] = kani::any::<Pixel>();
    assert!(over([blue, green, red, 255], below) == [blue, green, red, 255]);
    assert!(over([0; 4], below) == below);
}

/// 全てのバイト: 縁の掛け方は正確な積から 128 / 255 までしか離れず、割合 255 は変えず、0 は消す。透けない色を重ねればその色になり、完全に
/// 透ける色は下の画素のまま。
#[kani::proof]
#[kani::unwind(5)]
fn d2d_bytes_soften() {
    let (value, level): (u8, u8) = (kani::any(), kani::any());
    let [held, ..] = softened([value; 4], level);
    assert!((i32::from(held) * 255 - i32::from(value) * i32::from(level)).abs() <= 128);
    let below: Pixel = kani::any();
    assert!(softened(below, 255) == below && softened(below, 0) == [0; 4]);
    let [blue, green, red, _] = kani::any::<Pixel>();
    assert!(laid([blue, green, red, 255], below) == [blue, green, red, 255]);
    assert!(laid([0; 4], below) == below);
}
