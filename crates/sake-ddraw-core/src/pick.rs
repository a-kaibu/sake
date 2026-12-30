//! IDirect3DDevice の Pick と GetPickRecords の計算。
//!
//! Pick は矩形の左上の画素一つだけを見る。画面で時計回りの三角形が、[`scan`] の規則でその画素を覆えば当たる。通常の描画の塗りの規則とは違う。
//! カリングと塗り方の状態は見ず、線と点は当たらない (実機: guest/d3d1pick.golden)。

mod scan;

use sake_num::Clamped as _;
use sake_raster::soft3d::vertex::Vertex;
use sake_save::Save;

use crate::execute::VERTEX;
use crate::vertices::vertices;

/// 三角形の命令の記録の大きさ。
const RECORD: u32 = 8;
/// D3DPICKRECORD の大きさ。
pub const PICK_RECORD: usize = 12;
/// D3DOP_TRIANGLE。
const TRIANGLE: u32 = 3;

/// 調べる画素 (D3DRECT の x1 と y1)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    /// 列。
    pub column: i32,
    /// 行。
    pub row: i32,
}

/// 当たった三角形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Hit {
    /// 命令の並びの始めからの、三角形の記録の位置。
    pub offset: u32,
    /// 当たった画素の深度 (float のビット)。8.24 の固定小数の上の 24 ビットを 65536 で割った値。
    pub depth: u32,
}

/// 頂点の並びが三角形に分かれない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uneven;

/// 三角形の命令一つ分の頂点 `bytes` (記録の順に三つずつ) のうち、画素 `at` を覆うもの。最初の記録は命令の並びの `offset` にある。
///
/// # 契約
/// - 後: 画面で反時計回りか面積の無い三角形は当たらない。当たりは記録の順で、深度で捨てない @test(sake_ddraw_core::pick::tests::only_clockwise_triangles_are_hit)
///
/// # Errors
///
/// 並びが三角形に分かれなければ [`Uneven`]。
pub fn hits(bytes: &[u8], offset: u32, at: At) -> Result<Vec<Hit>, Uneven> {
    let (triangles, rest) = bytes.as_chunks::<{ 3 * VERTEX }>();
    if !rest.is_empty() {
        return Err(Uneven);
    }
    let mut found = Vec::new();
    let mut offset = offset;
    for triangle in triangles {
        let corners: [Vertex; 3] = vertices(triangle, 3).and_then(|corners| corners.try_into().ok()).ok_or(Uneven)?;
        if let Some(depth) = scan::depth_at(&corners, at) {
            found.push(Hit { offset, depth: depth.to_bits() });
        }
        offset = offset.saturating_add(RECORD);
    }
    Ok(found)
}

/// GetPickRecords が書く数と中身。呼び手の場所の数 `room` が当たりの数に満たなければ、何も書かない。
///
/// # 契約
/// - 後: 数はいつも当たりの数。中身は場所が足りるときだけで、一つ 12 バイト @test(sake_ddraw_core::pick::tests::records_are_written_only_when_all_fit)
#[must_use]
pub fn answer(found: &[Hit], room: u32) -> (u32, Vec<u8>) {
    let count = u32::clamped(found.len());
    let written = if room >= count { found } else { &[] };
    let mut bytes = Vec::new();
    for hit in written {
        for word in [TRIANGLE, hit.offset, hit.depth] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    (count, bytes)
}

pub mod calls;
#[cfg(test)]
mod tests;
