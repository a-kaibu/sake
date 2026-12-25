//! Direct3D 9 のオブジェクトの種類の関数の表の証明。Windows 実機との照合は guest/d3d9init.c の縦断試験。

use super::super::declaration::Declaration;
use super::{Buffer, ComKind, Kind, Shader, Stage, Surface};
use sake::guest::Va;

/// 段の面か、中身の要らない種類の一つ。
fn any_kind() -> Kind {
    let buffer = || Buffer { device: kani::any(), length: kani::any(), usage: kani::any(), form: kani::any(), pool: kani::any(), base: Va::new(kani::any()) };
    match kani::any::<u8>() % 6 {
        0 => Kind::Factory,
        1 => Kind::VertexBuffer(buffer()),
        5 => Kind::IndexBuffer(buffer()),
        2 => Kind::Declaration(Declaration { device: kani::any(), elements: Vec::new() }),
        4 => Kind::Shader(Shader { device: kani::any(), stage: if kani::any() { Stage::Vertex } else { Stage::Pixel }, words: Vec::new() }),
        _ => Kind::Surface(Surface::Level { texture: kani::any(), face: kani::any(), level: kani::any() }),
    }
}

/// インターフェイスが IDirect3D9 のものなのは工場だけで、どの種類も自分のものを得る。関数の表の実体は、表の先の全ての関数を Kani が
/// 読むので触れない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_kind_interfaces() {
    let kind = any_kind();
    let own = match &kind {
        Kind::Factory => ComKind::Factory,
        Kind::VertexBuffer(_) => ComKind::VertexBuffer,
        Kind::IndexBuffer(_) => ComKind::IndexBuffer,
        Kind::Declaration(_) => ComKind::Declaration,
        Kind::Shader(Shader { stage: Stage::Vertex, .. }) => ComKind::VertexShader,
        Kind::Shader(Shader { stage: Stage::Pixel, .. }) => ComKind::PixelShader,
        _ => ComKind::Surface,
    };
    let made = kind.com_kind();
    assert_eq!(made, own);
    assert_eq!(made == ComKind::Factory, matches!(kind, Kind::Factory));
    std::mem::forget(kind);
}
