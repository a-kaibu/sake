//! 枠の用意の段階の、全ての段階についての性質。

use super::Border;

/// 三つの段階の全て: 用意は一度だけ真で、まだ送っていない WM_NCPAINT を忘れさせない。描いた印は一度だけ真で、用意していない枠を用意したことに
/// しない。
#[kani::proof]
#[kani::unwind(1)]
fn user_border_stages() {
    let before = match kani::any::<u8>() % 3 {
        0 => Border::Raw,
        1 => Border::Ready,
        _ => Border::Unpainted,
    };
    let mut prepared = before;
    assert_eq!(prepared.prepare(), before == Border::Raw);
    assert_eq!(prepared, if before == Border::Unpainted { before } else { Border::Ready });
    assert!(!prepared.prepare());
    let mut painted = before;
    assert_eq!(painted.painted(), before == Border::Unpainted);
    assert_eq!(painted, if before == Border::Raw { before } else { Border::Ready });
    assert!(!painted.painted());
    let mut shown = before;
    shown.shown(true);
    assert_eq!(shown, Border::Unpainted);
    shown = before;
    shown.shown(false);
    assert_eq!(shown, painted);
}
