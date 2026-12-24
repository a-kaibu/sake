//! QueryInterface の純粋な規則の証明。

use super::own_iid;
use crate::win::ddraw::proofs::{any_draw, any_surface};
use crate::win::ddraw::{Kind, Owner, VertexBuffer7};

/// 自分のインターフェイスだけを持つ物の IID: 頂点バッファはどの持ち主・形・数・番地でも IDirect3DVertexBuffer7 の IID、版ごとの
/// インターフェイス・テクスチャ・明るさの表は IID を持たない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_child_answers_its_own_iid() {
    let (core, fvf, numverts, memory): (u32, u32, u32, u32) = kani::any();
    let (kind, buffer) = match kani::any::<u8>() {
        0 => (Kind::VertexBuffer7(VertexBuffer7 { owner: Owner::borrowed(core), fvf, numverts, memory }), true),
        1 => (Kind::SurfaceFace { core, version: any_surface() }, false),
        2 => (Kind::DrawFace { core, version: any_draw() }, false),
        3 => (Kind::Texture { core }, false),
        _other => (Kind::Gamma { core }, false),
    };
    let expected = 0xA829_06C9_A000_07A4_11D2_4861_F504_9E7D_u128.to_le_bytes();
    let answer = own_iid(&kind).map(u128::from_le_bytes);
    assert_eq!(answer, buffer.then_some(u128::from_le_bytes(expected)));
    core::mem::forget(kind);
}
