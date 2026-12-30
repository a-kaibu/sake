//! `GradientFill` と `GdiGradientFill`: 矩形と三角形のグラデーション。
//!
//! 実機で測った規則 (guest/gdigrad.golden、guest/msimg.golden、guest/gradtri.golden、guest/gradrect.golden):
//! - 矩形は頂点の番号の組で、頂点の論理の座標が左上を含み右下を含まない矩形を決める。縦 (`RECT_V`) なら色は y だけで変わる。
//! - 矩形の番号が頂点の数と等しい要素は何も描かず、超える要素があれば全体が何も描かずに FALSE。三角形は等しい番号でも FALSE。
//! - 色の歩みは [`sake_raster::gdi::gradient`]、16 ビットの面の並びは描く色の規則。

#[cfg(test)]
mod tests;

use sake_raster::gdi::gradient::{self, Corner};
use sake_winapi::args::{DataLength, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::dib::Blitting;
use super::transfer::refused;
use super::{device_point, draw_target};
use crate::blt::{Figures, Gradient};
use crate::canvas::Target;
use crate::cases::Gdi32Case;
use crate::clipping::drawn;
use crate::transfer::{Elements, vertex_bytes};

/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;
/// `GRADIENT_FILL_RECT_V`。
const RECT_V: u32 = 1;
/// `GRADIENT_FILL_TRIANGLE`。
const TRIANGLES: u32 = 2;

/// TRIVERTEX: 位置と、16 ビットの赤・緑・青・アルファ。
#[derive(Clone, Copy)]
struct Vertex {
    /// 論理の座標。
    at: [i32; 2],
    /// 青・緑・赤・アルファ (書く 32 ビットの画素のバイトの順)。
    colors: [u16; 4],
}

impl Vertex {
    /// TRIVERTEX の 16 バイトを読む。
    const fn read(bytes: &[u8; 16]) -> Vertex {
        let [x0, x1, x2, x3, y0, y1, y2, y3, r0, r1, g0, g1, b0, b1, a0, a1] = *bytes;
        Vertex {
            at: [i32::from_le_bytes([x0, x1, x2, x3]), i32::from_le_bytes([y0, y1, y2, y3])],
            colors: [u16::from_le_bytes([b0, b1]), u16::from_le_bytes([g0, g1]), u16::from_le_bytes([r0, r1]), u16::from_le_bytes([a0, a1])],
        }
    }

    /// 装置の座標の頂点にする。座標の和は 32 ビットで折り返す。
    fn placed(&self, target: &Target) -> Result<Corner, Halt> {
        let at = device_point(target, self.at[0], self.at[1])?;
        let low = |value: i64| {
            let [a, b, c, d, ..] = value.to_le_bytes();
            i32::from_le_bytes([a, b, c, d])
        };
        Ok(Corner { x: low(at.x), y: low(at.y), color: self.colors })
    }
}

/// `len` バイトを読む。読めなければ `case` で扱わない。
fn read(guest: &mut Guest<'_>, at: Va, len: usize, case: Gdi32Case) -> Result<Vec<u8>, Halt> {
    guest.read_vec(at, len).map_err(|_fault| refused(case))
}

/// `GradientFill`: 矩形と三角形のグラデーションを clip の中に塗る。
///
/// NULL の DC・頂点・要素、0 の数、知らない形は `ERROR_INVALID_PARAMETER` で FALSE。番号が頂点の数を超える (三角形は以上の)
/// 要素があるか、座標が ±2^27 の外なら最後のエラーを変えずに FALSE。矩形は TRUE、三角形は最後に掛かった三角形に面積があれば TRUE。
///
/// # Errors
///
/// DC でないハンドル、読めない頂点か要素、番号の色の面で逆引きの表に書かれないますの色。
pub fn gradient_fill(lent: Blitting<'_>, (dc, vertices, nvertices, elements, nelements, mode): (Hdc, Va, DataLength, Va, DataLength, Number)) -> Result<Answer, Halt> {
    if dc.0 == 0 || vertices.get() == 0 || elements.get() == 0 || nvertices.0 == 0 || nelements.0 == 0 || mode.0 > TRIANGLES {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let mut guest = Guest::new(&mut *lent.memory, lent.process);
    let bytes = read(&mut guest, vertices, vertex_bytes(nvertices.0), Gdi32Case::UnreadableVertex)?;
    let read_vertices: Vec<Vertex> = bytes.as_chunks::<16>().0.iter().map(Vertex::read).collect();
    let width: u32 = if mode.0 == TRIANGLES { 3 } else { 2 };
    let length = Elements { count: nelements.0, corners: width }.bytes();
    let bytes = read(&mut guest, elements, length, Gdi32Case::UnreadableElement)?;
    let indices: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let limit = if mode.0 == TRIANGLES { nvertices.0 } else { nvertices.0.saturating_add(1) };
    if indices.iter().any(|&index| index >= limit) {
        return Ok(Answer::new(FALSE));
    }
    let target = draw_target(lent.table, dc)?;
    let mut corners = Vec::with_capacity(read_vertices.len());
    for vertex in &read_vertices {
        corners.push(vertex.placed(&target)?);
    }
    let Some(extent) = gradient::extent(&corners, indices.iter().copied()) else { return Ok(Answer::new(FALSE)) };
    let clipped = target.clip.intersect(extent);
    let Some(bounds) = clipped.bounds() else { return Ok(Answer::new(TRUE)) };
    let halftone_palette = lent.table.halftone_palette(target.dc.palette);
    let figures = if mode.0 == TRIANGLES {
        Figures::Triangles(indices.as_chunks::<3>().0.to_vec())
    } else {
        Figures::Rectangles { pairs: indices.as_chunks::<2>().0.to_vec(), vertical: mode.0 == RECT_V }
    };
    let painted = Gradient { corners, figures, extent, halftone_palette }.draw(lent.table, &mut guest, &target, &clipped, bounds).map_err(drawn)?;
    Ok(Answer::new(if painted { TRUE } else { FALSE }))
}
