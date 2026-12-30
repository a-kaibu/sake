//! 描き手の答えの進み方の証明。

use super::{Asking, Next, step};
use crate::snap::Grid;

/// 描き手の答えの進み方: 揃え方の問い合わせの失敗だけが終わりになり、描く呼び出しは答えに依らず続き、問い合わせは決まった順に進む。
#[kani::proof]
#[kani::unwind(25)]
fn dwrite_draw_steps() {
    let words: [u32; 6] = kani::any();
    let (result, pixels): (u32, u32) = (kani::any(), kani::any());
    let grid = if kani::any() { Some(Grid { pixels, matrix: kani::any() }) } else { None };
    let failed = result >= 0x8000_0000;
    let painting = Asking::Painting(grid);
    assert_eq!(step(painting, result, &[]), Some(Next::Ask(painting)));
    for asking in [Asking::Snapping, Asking::Pixels, Asking::Transform(pixels)] {
        assert_eq!(step(asking, result, &words) == Some(Next::Stop), failed);
    }
    let newer = words[5];
    assert_eq!(step(Asking::Newer, result, &words), Some(if newer == 0 { Next::Ask(Asking::Snapping) } else { Next::Newer(newer) }));
    if !failed {
        let after = if words[0] == 0 { Asking::Pixels } else { Asking::Painting(None) };
        assert_eq!(step(Asking::Snapping, result, &words), Some(Next::Ask(after)));
        assert_eq!(step(Asking::Pixels, result, &words), Some(Next::Ask(Asking::Transform(words[0]))));
        assert_eq!(step(Asking::Transform(pixels), result, &words), Some(Next::Ask(Asking::Painting(Some(Grid { pixels, matrix: words })))));
    }
}
