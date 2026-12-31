//! 折り返しの要る最小の幅 (IDWriteTextLayout::DetermineMinWidth)。
//!
//! Windows 実機 (guest/dwhit.golden) で測った規則: 折り返せる所で分けた文字の並びの、後ろの空白を除く幅の最も大きいもの。
//! 折り返しの方法と切り詰めの性質には関わらない。

use crate::typeset::Piece;

/// まとまりの並び `pieces` の、折り返しの要る最小の幅。
///
/// # 契約
/// - 後: 折り返せる所か必ず折り返す所で分けた並びの、後ろの空白を除く幅の最も大きいもの @test(the_narrowest_width_is_the_widest_word)
#[must_use]
pub fn narrowest(pieces: &[Piece]) -> f32 {
    let (mut widest, mut across, mut inked) = (0.0_f32, 0.0_f32, 0.0_f32);
    for piece in pieces {
        across += piece.cluster.width;
        if !piece.cluster.is_white() {
            inked = across;
        }
        if piece.cluster.wraps || piece.cluster.forced {
            widest = widest.max(inked);
            (across, inked) = (0.0, 0.0);
        }
    }
    widest.max(inked)
}
