//! DrawDibDraw の大きさの決め方と画像に収める規則の、任意の値についての性質。

use super::{clipped, or_own};

/// -1 の大きさだけが代わりの大きさになる。任意の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn msvfw32_own_size() {
    let (asked, own): (i32, i32) = (kani::any(), kani::any());
    let got = or_own(asked, own);
    assert!(if asked == -1 { got == own } else { got == asked });
}

/// 収めた長さは、求めた長さ以下で、画像の中に収まる最も長いもの。任意の始め・長さ・大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn msvfw32_clipped() {
    let (from, len, whole): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let rest = i64::from(whole) - i64::from(from);
    match clipped(from, len, whole) {
        None => assert!(from < 0 || rest < i64::from(i32::MIN)),
        Some(got) => {
            assert!(from >= 0 && got <= len);
            assert_eq!(i64::from(got), i64::from(len).min(rest.max(0)));
        }
    }
}
