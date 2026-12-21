//! 走査変換の純な関数の証明。

use super::{corner, nearest};

/// 任意の 16 ビットの分子と 8 ビットの分母で、答えが最も近い整数 (半分は 0 から遠い方) で、0 の分母は 0 であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_scan_nearest() {
    let n: i16 = kani::any();
    let d: i8 = kani::any();
    let got = nearest(i64::from(n), i64::from(d));
    if d == 0 {
        assert_eq!(got, 0);
    } else {
        let (n, d) = (i64::from(n), i64::from(d));
        // 残りの 2 倍は分母以下で、ちょうど半分なら商は 0 から遠い方。
        let rest = n - got * d;
        assert!(rest.abs() * 2 <= d.abs());
        if rest.abs() * 2 == d.abs() {
            assert!((got * d).abs() > n.abs());
        }
    }
}

/// 任意の前後の向きで、縦に通り抜ける頂点は向きの交わり一つ、水平でない折り返しは両方、水平の辺の混じる折り返しは無しで、
/// 向きを逆にたどると灯り始めと灯り終えが入れ替わること (水平の辺の無いとき)。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_scan_corner() {
    let sign = || {
        let value: i64 = kani::any();
        kani::assume((-1..=1).contains(&value));
        value
    };
    let (before, after) = ((sign(), sign()), (sign(), sign()));
    kani::assume(before != (0, 0) && after != (0, 0));
    let got = corner(before, after);
    match (before.1, after.1) {
        (1, 1) => assert_eq!(got, (true, false)),
        (-1, -1) => assert_eq!(got, (false, true)),
        (1, -1) | (-1, 1) => assert_eq!(got, (true, true)),
        // 右向きの水平の辺は、入るときは下り、出るときは上り。
        (0, up) if up != 0 => assert_eq!(got, if (before.0 < 0) == (up > 0) { (up > 0, up < 0) } else { (false, false) }),
        (up, 0) if up != 0 => assert_eq!(got, if (after.0 > 0) == (up > 0) { (up > 0, up < 0) } else { (false, false) }),
        _ => assert_eq!(got, if before.0 == after.0 { (false, false) } else { (before.0 < 0, before.0 > 0) }),
    }
    if before.1 != 0 && after.1 != 0 {
        let back = corner((-after.0, -after.1), (-before.0, -before.1));
        assert_eq!(back, (got.1, got.0));
    }
}
