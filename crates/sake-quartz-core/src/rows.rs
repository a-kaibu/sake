//! 絵の画素の並びの計算。

#[cfg(kani)]
mod proofs;

/// 一行の形。
#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// 一行の画素の数。
    pub width: usize,
    /// 一画素の残すバイトの数 (3 か 4)。
    pub kept: usize,
}

/// B・G・R・0 の画素 `whole` (上の行から、一行 `width` 画素) の、下の行からの、一画素 `kept` バイトの並び。
///
/// # 契約
/// - 後: 行は下から上へ、一行は画素の初めの `kept` バイト (4 なら全て、他は 3) を左から並べて 4 バイトの境まで 0 @kani(quartz_movie_rows)
#[must_use]
pub fn bottom_up(whole: &[u8], Row { width, kept }: Row) -> Vec<u8> {
    let stride = width.saturating_mul(kept).next_multiple_of(4);
    let rows = whole.chunks_exact(width.saturating_mul(4).max(1));
    let mut out = Vec::with_capacity(stride.saturating_mul(rows.len()));
    for row in rows.rev() {
        let end = out.len().saturating_add(stride);
        if kept == 4 {
            out.extend_from_slice(row);
        } else {
            out.extend(row.as_chunks::<4>().0.iter().flat_map(|[blue, green, red, _]| [*blue, *green, *red]));
        }
        out.resize(end, 0);
    }
    out
}
