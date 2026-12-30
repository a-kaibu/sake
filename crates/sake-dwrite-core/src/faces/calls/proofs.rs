//! 書体の実体の番号の性質。

use super::known_glyph;

/// 実体に在る番号はそのままで、無い番号は 0。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_known_glyphs() {
    let (glyph, glyphs): (u16, u32) = (kani::any(), kani::any());
    let known = known_glyph(glyph, glyphs);
    assert!(glyphs == 0 || u32::from(known) < glyphs);
    assert!(if u32::from(glyph) < glyphs { known == glyph } else { known == 0 });
}
