//! 1 ビットの模様のならしの証明。

use super::{Tones, around, smoothed};
use sake_geom::Size;

/// 任意の二つの明るさと、その間の任意の今の明るさで、直した明るさも二つの間に収まる。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(cadical)]
fn gdi_smooth_between() {
    let (dark, light): (u8, u8) = kani::any();
    kani::assume(dark <= light);
    let tones = Tones { dark, light };
    assert!(u16::from(tones.middle()) == (u16::from(dark) + u16::from(light) + 1) / 2);
    let now: u8 = kani::any();
    kani::assume(dark <= now && now <= light);
    let eased = tones.eased(now, kani::any());
    assert!(dark <= eased && eased <= light);
    // 先の二つが暗ければ、必ず今の明るさを超えない。
    assert!(tones.eased(now, [false, false]) <= now);
}

/// 任意の長さと、その中で隣り合う任意の二つの位置で、外側の隣も模様の中にあり、二つの間の隣と違う。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn gdi_smooth_around() {
    let (first, length): (usize, usize) = kani::any();
    kani::assume(length >= 2 && first <= length - 2);
    let (before, after) = around(first, length);
    assert!(before < length && after < length);
    assert!(before == if first == 0 { 1 } else { first - 1 });
    assert!(after == if first + 2 == length { first } else { first + 2 });
}

/// 3x3 の全ての模様で、数は変わらず、暗い画素は暗いままか中間になり、明るい画素は二つの明るさの間に収まる。
#[kani::proof]
#[kani::unwind(10)]
#[kani::solver(cadical)]
fn gdi_smooth_small() {
    let lit: [bool; 9] = kani::any();
    let tones = Tones { dark: 33, light: 178 };
    let levels = smoothed(&lit, Size { width: 3, height: 3 }, tones);
    assert!(levels.len() == 9);
    let at: usize = kani::any();
    kani::assume(at < 9);
    if lit[at] {
        assert!(tones.dark <= levels[at] && levels[at] <= tones.light);
    } else {
        assert!(levels[at] == tones.dark || levels[at] == tones.middle());
    }
}
