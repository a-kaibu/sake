//! EndPaint の判断の証明。

use super::{Ended, Held, ended};

/// EndPaint: 返すのは自分のウィンドウの一時の DC だけ、残すのは使い続ける DC だけ。渡していない DC は NULL なら
/// ERROR_DC_NOT_FOUND、もう返したものなら何もせず、他は断る。任意の DC・持ち方・返した印。
#[kani::proof]
#[kani::unwind(1)]
fn user_end_paint() {
    let dc: u32 = kani::any();
    let released: bool = kani::any();
    let held = match kani::any::<u8>() % 4 {
        0 => None,
        1 => Some(Held::Other),
        2 => Some(Held::Temporary),
        _ => Some(Held::Kept),
    };
    let got = ended(dc, held, released);
    assert_eq!(got == Ended::Release, held == Some(Held::Temporary));
    assert_eq!(got == Ended::Keep, held == Some(Held::Kept));
    assert_eq!(got == Ended::Missing, held.is_none() && dc == 0);
    assert_eq!(got == Ended::Again, held.is_none() && dc != 0 && released);
}
