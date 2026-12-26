//! QueryInterface の純粋な規則の証明。

use super::own_iid;
use crate::ddraw::proofs::{any_draw, any_surface};
use crate::ddraw::{Kind, Owner, VertexBuffer7, VertexBufferVersion};

/// 自分のインターフェイスだけを持つ物の IID: 頂点バッファはどの持ち主・形・数・番地でも、版の IID、版ごとの
/// インターフェイス・テクスチャ・明るさの表は IID を持たない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_child_answers_its_own_iid() {
    let (core, fvf, numverts, memory): (u32, u32, u32, u32) = kani::any();
    let (caps, optimized, older): (u32, bool, bool) = kani::any();
    let version = if older { VertexBufferVersion::First } else { VertexBufferVersion::Seventh };
    let (kind, buffer) = match kani::any::<u8>() {
        0 => (Kind::VertexBuffer7(VertexBuffer7 { owner: Owner::borrowed(core), fvf, numverts, memory, caps, version, optimized }), true),
        1 => (Kind::SurfaceFace { core, version: any_surface() }, false),
        2 => (Kind::DrawFace { core, version: any_draw() }, false),
        3 => (Kind::Texture { core }, false),
        _other => (Kind::Gamma { core }, false),
    };
    let expected = if older { 0xF867_03C9_A000_DBA5_11D1_4A83_7A50_3555_u128 } else { 0xA829_06C9_A000_07A4_11D2_4861_F504_9E7D_u128 }.to_le_bytes();
    let answer = own_iid(&kind).map(u128::from_le_bytes);
    assert_eq!(answer, buffer.then_some(u128::from_le_bytes(expected)));
    core::mem::forget(kind);
}
