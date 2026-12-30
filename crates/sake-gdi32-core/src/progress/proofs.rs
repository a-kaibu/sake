//! 視覚スタイルの進み具合の棒の部品の Kani の検証。

use super::{Numbered, Part, margins};

/// 任意の番号: 状態 1 の部品 1・5・7・8 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_progress_parts() {
    let (part, state): (u32, u32) = (kani::any(), kani::any());
    let known = match part {
        1 => Some(Part::Frame),
        5 => Some(Part::Fill),
        7 => Some(Part::Pulse { share: 255 }),
        8 => Some(Part::Light),
        _ => None,
    };
    assert_eq!(Part::numbered(Numbered { part, state }), known.filter(|_| state == 1));
}

/// 任意の幅: 空きは 0 か 1 で、塗る幅は、幅が広いほど狭くならず、幅の無いものにもならない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_progress_margins() {
    let width: i64 = kani::any();
    kani::assume(width > 0 && width < i64::from(i32::MAX));
    let filled = |width: i64| width - margins(width).before - margins(width).after;
    assert!((0..=1).contains(&margins(width).before) && (0..=1).contains(&margins(width).after));
    assert!(filled(width) > 0 && filled(width + 1) >= filled(width));
}
