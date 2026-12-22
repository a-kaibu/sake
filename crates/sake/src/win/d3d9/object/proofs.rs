//! Direct3D 9 のオブジェクトの種類の関数の表と、参照の数え方の証明。Windows 実機との照合は guest/d3d9init.c の縦断試験。

use super::{Kind, Lowered, Object, Surface, VertexBuffer};
use crate::guest::Va;
use crate::win::d3d9::vtables;

/// 段の面か、中身の要らない種類の一つ。
fn any_kind() -> Kind {
    match kani::any::<u8>() % 6 {
        0 => Kind::Factory,
        1 => Kind::VertexBuffer(VertexBuffer { device: kani::any(), length: kani::any(), usage: kani::any(), fvf: kani::any(), pool: kani::any(), base: Va::new(kani::any()) }),
        2 => Kind::Declaration { device: kani::any() },
        4 => Kind::PixelShader { device: kani::any() },
        3 => Kind::Surface(Surface::Level { texture: kani::any(), level: kani::any() }),
        _ => Kind::StateBlock { device: kani::any() },
    }
}

/// 関数の表が IDirect3D9 のものなのは工場だけで、どの種類も自分の表を得る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_kind_interfaces() {
    let kind = any_kind();
    let own = match &kind {
        Kind::Factory => &vtables::IDIRECT3D9,
        Kind::VertexBuffer(_) => &vtables::IDIRECT3DVERTEXBUFFER9,
        Kind::Declaration { .. } => &vtables::IDIRECT3DVERTEXDECLARATION9,
        Kind::PixelShader { .. } => &vtables::IDIRECT3DPIXELSHADER9,
        Kind::Surface(_) => &vtables::IDIRECT3DSURFACE9,
        _ => &vtables::IDIRECT3DSTATEBLOCK9,
    };
    let made = kind.interface();
    assert!(std::ptr::eq(made, own));
    assert_eq!(std::ptr::eq(made, &vtables::IDIRECT3D9), matches!(kind, Kind::Factory));
    std::mem::forget(kind);
}

/// AddRef は一つ増やした数で、あふれれば変えない。Release は一つ減らし、残りがあればその数、無くなれば壊す。段の面はテクスチャに任せて変えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_reference_counts() {
    let refs: u32 = kani::any();
    let mut object = Object { refs, kind: any_kind() };
    let shared = if let Kind::Surface(Surface::Level { texture, .. }) = &object.kind { Some(*texture) } else { None };
    if kani::any() {
        assert_eq!(object.raise(), refs.checked_add(1));
        assert_eq!(object.refs, refs.saturating_add(1));
    } else {
        let left = refs.saturating_sub(1);
        let expected = match shared {
            Some(texture) => Lowered::Shared { texture },
            None if left == 0 => Lowered::Gone,
            None => Lowered::Left(left),
        };
        assert_eq!(object.lower(), expected);
        assert_eq!(object.refs, if shared.is_some() { refs } else { left });
    }
    std::mem::forget(object);
}
