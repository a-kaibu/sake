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
