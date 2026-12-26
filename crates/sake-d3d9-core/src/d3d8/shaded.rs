//! 頂点シェーダーの出力を、ProcessVertices の行き先の頂点に書く形にする。
//!
//! 実機 (guest/d3d8vsout.golden): 色は oD0・oD1 の四成分を D3DCOLOR に丸め、反射の色の不透明度は oFog。座標の組 N は oT`N` の x から
//! 書いた数だけで、行き先の組の数が同じでなければ INVALIDCALL。書いていない所は行き先のまま。

#[cfg(test)]
mod tests;

use sake_raster::fixed3d::Shaded;

use crate::common::shader::vs::{Output, Outputs};
use crate::common::shader::Fault;

/// 全ての成分を書いた印。
const ALL: u8 = 0xF;

/// 出力の座標の組ごとの、書く成分の数。
///
/// # 契約
/// - 拒む: x から途切れずに書くのでない組は [`Fault::Unmeasured`]
/// - 後: 書かない組は `None` @test(sake_d3d9_core::d3d8::shaded)
///
/// 篩型で絞らない: どの印でも
pub fn counts(written: &Outputs) -> Result<[Option<u32>; 8], Fault> {
    let mut counts = [None; 8];
    for (count, coordinate) in counts.iter_mut().zip(&written.coordinates) {
        *count = match coordinate.written {
            0 => None,
            0x1 => Some(1),
            0x3 => Some(2),
            0x7 => Some(3),
            ALL => Some(4),
            _ => return Err(Fault::Unmeasured),
        };
    }
    Ok(counts)
}

/// oD0 か oD1 の一部の成分だけを書くか。行き先がその色を持つときの答えは測っていない。
///
/// # 契約
/// - 後: 書かない成分と書く成分の両方を持つ色があれば真 @test(sake_d3d9_core::d3d8::shaded)
///
/// 篩型で絞らない: どの印でも
#[must_use]
pub fn partial_colors(written: &Outputs) -> [bool; 2] {
    written.colors.map(|color| color.written != 0 && color.written != ALL)
}

/// 出力 `made` を、書く形にする。`written` は [`counts`] に渡した書く成分。
///
/// # 契約
/// - 後: 書いた出力だけを持つ @test(sake_d3d9_core::d3d8::shaded)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub fn shaded(made: &Outputs, counts: &[Option<u32>; 8]) -> Shaded {
    let value = |output: Output| (output.written != 0).then_some(output.value);
    let first = |output: Output| value(output).map(|[x, ..]| x);
    let [diffuse, specular] = made.colors.map(value);
    let mut coordinates = [None; 8];
    for ((slot, count), output) in coordinates.iter_mut().zip(counts).zip(&made.coordinates) {
        *slot = count.map(|count| (count, output.value));
    }
    Shaded { position: made.position.value, size: first(made.point_size), diffuse, specular, fog: first(made.fog), coordinates }
}
