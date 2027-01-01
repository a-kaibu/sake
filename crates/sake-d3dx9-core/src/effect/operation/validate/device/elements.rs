//! 確かめる時に置く頂点の宣言の要素 (guest/d3dxfxvalid.golden)。
//!
//! 効果が持ち続ける宣言は、位置と 8 組の 4 要素のテクスチャ座標。パスの宣言は、頂点シェーダーの入力の宣言を命令の順に並べ、
//! 全てを 3 要素にする。書く先の欄の絞り込みは見ない。

use crate::shader;

/// `dcl` の命令。
const DECLARE: u32 = 0x1F;
/// D3DSPR_INPUT。
const INPUT: u32 = 1;
/// D3DDECLTYPE_FLOAT3。
const FLOAT3: u32 = 2;
/// D3DDECLTYPE_FLOAT4。
const FLOAT4: u32 = 3;
/// D3DDECLUSAGE_TEXCOORD。
const TEXCOORD: u32 = 5;

/// D3DVERTEXELEMENT9 の一つ (流れ 0、方法は既定)。
fn element(bytes: &mut Vec<u8>, offset: u32, kind: u32, usage: u32, index: u32) {
    let [low, high, ..] = offset.to_le_bytes();
    bytes.extend_from_slice(&[0, 0, low, high]);
    bytes.extend([kind, 0, usage, index].iter().map(|value| value.to_le_bytes()[0]));
}

/// D3DDECL_END。
fn ended(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.extend_from_slice(&[0xFF, 0, 0, 0, 17, 0, 0, 0]);
    bytes
}

/// 効果が持ち続ける宣言の要素。
pub(super) fn probe() -> Vec<u8> {
    let mut bytes = Vec::new();
    element(&mut bytes, 0, FLOAT3, 0, 0);
    for (index, offset) in (0..8).zip((12..).step_by(16)) {
        element(&mut bytes, offset, FLOAT4, TEXCOORD, index);
    }
    ended(bytes)
}

/// 頂点シェーダーのコード `code` の入力に合わせた要素。入力の宣言が無ければ `None`。
pub(super) fn inputs(code: &[u8]) -> Option<Vec<u8>> {
    let words: Vec<u32> = code.as_chunks::<4>().0.iter().map(|four| u32::from_le_bytes(*four)).collect();
    let mut bytes = Vec::new();
    let mut offset = 0_u32;
    for item in shader::items(&words) {
        let &[usage, register] = item.tail else { continue };
        let kind = ((register >> 28) & 7) | ((register >> 8) & 0x18);
        if item.token & 0xFFFF != DECLARE || kind != INPUT {
            continue;
        }
        element(&mut bytes, offset, FLOAT3, usage & 0x1F, (usage >> 16) & 0xF);
        offset = offset.checked_add(12)?;
    }
    (!bytes.is_empty()).then(|| ended(bytes))
}

#[cfg(test)]
mod tests;
