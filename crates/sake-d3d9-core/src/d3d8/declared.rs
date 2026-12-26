//! 宣言だけの頂点シェーダー (コードの無い CreateVertexShader) の描画。固定の計算が、宣言の場所から読んだ値を、決まった番号の順に並べた頂点として使う。
//!
//! 実機 (guest/d3d8vsdraw.golden)。番号は D3DVSDE_*: 位置 0、重み 1、法線 3、点の大きさ 4、色 5、反射の色 6、座標 7 から 14。頂点の形 (D3DFVF) の並びと
//! 同じ順なので、番号の順につなぐだけで固定の計算の頂点になる。

#[cfg(test)]
mod tests;

use crate::common::shader::input::Format;

/// D3DVSDE の番号。
const POSITION: u32 = 0;
const WEIGHT: u32 = 1;
const NORMAL: u32 = 3;
const SIZE: u32 = 4;
const DIFFUSE: u32 = 5;
const SPECULAR: u32 = 6;
const FIRST_SET: u32 = 7;
/// 座標の組の数の上限。
const SETS: u32 = 8;

/// 宣言の (番号, 形) の並び `elements` (番号の順) と同じ頂点の形 (D3DFVF)。
///
/// # 契約
/// - 拒む: 位置が無いか、番号と形の組が固定の計算に無いか、座標の組が 7 番から途切れずに並ばなければ `None`
/// - 後: 番号の順につないだバイトがその形の頂点になる D3DFVF @test(sake_d3d9_core::d3d8::declared::a_declaration_makes_the_matching_fvf)
///
/// 篩型で絞らない: どの並びでも
#[must_use]
pub fn fvf(elements: &[(u32, Format)]) -> Option<u32> {
    let mut rest = elements.iter().copied();
    let mut next = rest.next();
    let (register, position) = next?;
    if register != POSITION {
        return None;
    }
    next = rest.next();
    let mut fvf = match position {
        Format::Float3 => 2,
        Format::Float4 => 4,
        Format::Float1 | Format::Float2 | Format::Color | Format::Bytes4 | Format::Short2 | Format::Short4 => return None,
    };
    if let Some((WEIGHT, format)) = next {
        let weights: u32 = match format {
            Format::Float1 => 1,
            Format::Float2 => 2,
            Format::Float3 => 3,
            Format::Float4 | Format::Color | Format::Bytes4 | Format::Short2 | Format::Short4 => return None,
        };
        // XYZB1 は 6、XYZB2 は 8、XYZB3 は 10。
        if fvf != 2 {
            return None;
        }
        fvf = 4_u32.saturating_add(weights.saturating_mul(2));
        next = rest.next();
    }
    for (register, format, bit) in [(NORMAL, Format::Float3, 0x10), (SIZE, Format::Float1, 0x20), (DIFFUSE, Format::Color, 0x40), (SPECULAR, Format::Color, 0x80)] {
        if let Some((found, given)) = next
            && found == register
        {
            if given != format {
                return None;
            }
            fvf |= bit;
            next = rest.next();
        }
    }
    let mut sets: u32 = 0;
    while let Some((register, format)) = next {
        if sets >= SETS || register != FIRST_SET.saturating_add(sets) {
            return None;
        }
        // D3DFVF_TEXCOORDSIZE の印: 2 個は 0、3 個は 1、4 個は 2、1 個は 3。
        let size: u32 = match format {
            Format::Float1 => 3,
            Format::Float2 => 0,
            Format::Float3 => 1,
            Format::Float4 => 2,
            Format::Color | Format::Bytes4 | Format::Short2 | Format::Short4 => return None,
        };
        fvf |= size.wrapping_shl(16_u32.saturating_add(sets.saturating_mul(2)));
        sets = sets.saturating_add(1);
        next = rest.next();
    }
    Some(fvf | sets << 8)
}
