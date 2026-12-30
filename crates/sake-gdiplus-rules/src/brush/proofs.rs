//! 網かけの形の番号 (`Hatch::checked`) と筆の答え・写しの、全ての値についての性質。

use super::{Brush, Hatch};

/// 受け取るのは 0 から 52 だけで、番号と色はそのまま持つ。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_hatch_styles() {
    let (style, fore, back): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    match (Hatch { style, fore, back }).checked() {
        Some(hatch) => assert!(style < 53 && hatch.style == style && hatch.fore == fore && hatch.back == back),
        None => assert!(style > 52),
    }
}

/// 種類の番号は塗り方で決まり、写しは塗り方を変えず、一色の筆の色と、網かけの筆の初めの色 1 を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_brush_answers() {
    let (color, style, fore, back): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let solid = Brush::Solid { color };
    assert!(solid.kind() == 0 && solid.color() == Some(color));
    let shown = solid.hatch().unwrap();
    assert!(shown.style == 0 && shown.fore == 0xff00_0000 && shown.back == 0xff00_0000);
    assert!(solid.copied().color() == Some(color));
    if let Some(hatch) = (Hatch { style, fore, back }).checked() {
        let copy = Brush::Hatch { color, hatch }.copied();
        assert!(copy.color() == Some(1) && copy.kind() == 1 && copy.hatch() == Some(hatch));
    }
}
