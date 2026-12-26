//! 932 の表の性質。

/// 932 の ANSI: 任意の UTF-16 の単位が一バイトか二バイトになり (変換できなければ既定の文字)、ASCII はそのまま。
#[kani::proof]
#[kani::unwind(16)]
fn every_unit_has_japanese_bytes() {
    super::japanese_ansi_holds(kani::any());
}
