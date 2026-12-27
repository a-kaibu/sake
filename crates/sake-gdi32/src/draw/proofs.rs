//! GDI の描画先の Kani ハーネス。

use sake::win::Reply;

/// PolyPolyline の点の数: 任意の 3 つの数で、どれかが 2 より少ないときだけ断り、他は並びのまま。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_point_counts() {
    let words: [[u8; 4]; 3] = kani::any();
    let counts = words.map(u32::from_le_bytes);
    match super::line::point_counts(&words) {
        Some(found) => {
            let at: usize = kani::any();
            kani::assume(at < 3);
            assert!(found.len() == 3 && found[at] == counts[at] && counts[at] >= 2);
        }
        None => assert!(counts[0] < 2 || counts[1] < 2 || counts[2] < 2),
    }
}

/// 伸縮する転送 (StretchBlt・PlgBlt) の始めの答え: 任意の DC と大きさで、NULL の DC は FALSE、0 か負の大きさは TRUE、他は転送する。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_nothing_to_stretch() {
    let (dc, width, height): (u32, i32, i32) = kani::any();
    let answer = super::blit::nothing_to_stretch(dc, width.cast_unsigned(), height.cast_unsigned());
    let transferring = dc != 0 && width > 0 && height > 0;
    match answer {
        Some(Reply::Return(value)) => assert!(!transferring && value == u32::from(dc != 0)),
        None => assert!(transferring),
        Some(_) => unreachable!(),
    }
}
