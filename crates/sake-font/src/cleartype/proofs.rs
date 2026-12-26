//! 走査変換の丸めと頂点の規則、太字の大きさの証明。

use super::emboldening;
use super::scan::{corner, nearest};

/// 任意の 16 ビットの被除数と 0 でない 8 ビットの除数で、商は最も近い整数で、半分は 0 から遠い方。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_scan_nearest() {
    let n: i16 = kani::any();
    let d: i8 = kani::any();
    let (n, d) = (i64::from(n), i64::from(d));
    let got = nearest(n, super::Over(d));
    if d == 0 {
        assert_eq!(got, 0);
        return;
    }
    let rest = (n - got * d).abs() * 2;
    assert!(rest <= d.abs());
    if rest == d.abs() {
        assert!((got * d).abs() > n.abs());
    }
}

/// 任意の辺の向きの組で、通り抜け・折り返し・水平の辺の混じる頂点の灯り始めと灯り終えが規則の通り。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_scan_corner() {
    let sign = || -> i64 {
        let value: i64 = kani::any();
        kani::assume((-1..=1).contains(&value));
        value
    };
    let (before, after) = ((sign(), sign()), (sign(), sign()));
    kani::assume(before != (0, 0) && after != (0, 0));
    let (starts, ends) = corner(super::scan::Bend { before, after });
    // 上りで通り抜ければ灯り始め、下りで通り抜ければ灯り終え。
    if before.1 > 0 && after.1 > 0 {
        assert_eq!((starts, ends), (true, false));
    }
    if before.1 < 0 && after.1 < 0 {
        assert_eq!((starts, ends), (false, true));
    }
    // 水平でない折り返しは一つの標本 (灯り始めてすぐ終わる)。
    if before.1 * after.1 < 0 {
        assert_eq!((starts, ends), (true, true));
    }
    // 水平の辺が混じる頂点: 左から来て下るか、右から来て上るか、上って右へ出るか、下って左へ出るときだけ通り抜けになる。
    if before.1 == 0 && after.1 != 0 {
        assert_eq!((starts, ends), (before.0 < 0 && after.1 > 0, before.0 > 0 && after.1 < 0));
    }
    if before.1 != 0 && after.1 == 0 {
        assert_eq!((starts, ends), (before.1 > 0 && after.0 > 0, before.1 < 0 && after.0 < 0));
    }
}

/// 任意の大きさで、上へ重ねる行は (20 倍 - 10) / 1000 の切り捨て、右へ重ねる画素はそれより 1 多い。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_emboldening() {
    let ppem: u32 = kani::any();
    kani::assume(ppem <= 0xFFFF);
    let (right, up) = emboldening(ppem);
    assert_eq!(right, up + 1);
    if ppem == 0 {
        assert_eq!(up, 0);
    } else {
        assert!(up * 1000 <= ppem * 20 - 10 && ppem * 20 - 10 < (up + 1) * 1000);
    }
}
