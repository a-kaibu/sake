//! ps_1_1 のレジスタの語の Kani の証明。

use super::Pixel11;

/// 読めるのは、修飾の無い r・v・c・t の語だけで、番号は範囲の中、r は書いた成分、t は標本したテクスチャだけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_shader_registers() {
    let shader = Pixel11 { temps: kani::any::<u8>().into(), sampled: u32::from(kani::any::<u8>() & 15), arithmetic: kani::any() };
    let word: u32 = kani::any();
    let mask: u32 = kani::any();
    kani::assume(matches!(mask, 7 | 8 | 15));
    if !shader.reads(word, mask) {
        return;
    }
    let (kind, number) = (word >> 28, word & 0xFF);
    assert_eq!(word & 0x0F00_FF00, 0);
    let read = if word >> 16 & 0xFF == 0xFF { 8 } else { mask };
    match kind {
        8 => assert!(number < 2 && (shader.temps >> (4 * number) & read) == read),
        9 => assert!(number < 2),
        10 => assert!(number < 8),
        _ => assert!(kind == 11 && number < 4 && shader.sampled & (1 << number) != 0),
    }
}
